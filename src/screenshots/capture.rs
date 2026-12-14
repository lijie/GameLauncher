use anyhow::{Context, Result, ensure};
use image::RgbImage;
use std::{sync::mpsc, time::Duration};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::HWND,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*, Dxgi::IDXGIDevice},
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowDisplayAffinity, GetWindowThreadProcessId,
        },
    },
    core::{Interface, factory},
};

pub(super) fn foreground(pid: u32) -> Option<usize> {
    let mut owner = 0;
    unsafe {
        let hwnd = GetForegroundWindow();
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        (owner == pid && !hwnd.is_invalid()).then_some(hwnd.0 as usize)
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub(super) fn capture(pid: u32, window: usize) -> Result<RgbImage> {
    ensure!(foreground(pid) == Some(window), "游戏已切到后台");
    let hwnd = HWND(window as _);
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apartment = Apartment;
    let mut affinity = 0;
    let _ = unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) };
    ensure!(affinity == 0, "窗口限制捕获");
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
    let size = item.Size()?;
    ensure!(size.Width > 0 && size.Height > 0, "窗口尺寸无效");
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device = device.context("无法创建设备")?;
    let context = context.context("无法创建设备上下文")?;
    let dxgi: IDXGIDevice = device.cast()?;
    let direct: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    let (notify, ready) = mpsc::sync_channel(1);
    let token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        let _ = notify.try_send(());
        Ok(())
    }))?;
    let result = (|| {
        session.SetIsCursorCaptureEnabled(false)?;
        ensure!(foreground(pid) == Some(window), "游戏窗口已改变");
        session.StartCapture()?;
        ready
            .recv_timeout(Duration::from_secs(2))
            .context("等待游戏画面超时")?;
        let frame = pool.TryGetNextFrame()?;
        let actual = frame.ContentSize()?;
        ensure!(size == actual, "截图时窗口尺寸发生变化");
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture = unsafe { access.GetInterface::<ID3D11Texture2D>()? };
        read_pixels(
            &device,
            &context,
            &texture,
            size.Width as u32,
            size.Height as u32,
        )
    })();
    let _ = pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = pool.Close();
    result
}

fn read_pixels(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Result<RgbImage> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    ensure!(desc.Width >= width && desc.Height >= height, "捕获纹理过小");
    desc.Usage = D3D11_USAGE_STAGING;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.BindFlags = 0;
    desc.MiscFlags = 0;
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
    let staging = staging.context("无法创建截图缓冲区")?;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    // The staging texture remains mapped while copying each visible BGRA row, excluding GPU padding.
    unsafe {
        context.CopyResource(&staging, texture);
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        for y in 0..height as usize {
            let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
            let row = std::slice::from_raw_parts(start, width as usize * 4);
            for p in row.as_chunks::<4>().0 {
                pixels.extend_from_slice(&[p[2], p[1], p[0]]);
            }
        }
        context.Unmap(&staging, 0);
    }
    ensure!(pixels.iter().any(|&v| v != 0), "捕获结果为全黑画面");
    RgbImage::from_raw(width, height, pixels).context("截图数据无效")
}
