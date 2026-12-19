# src/screenshots

## Overview
Windows Graphics Capture helper capturing a single BGRA frame from a running game's foreground window via D3D11 staging textures and converting it to an `image::RgbImage`.

## Interface
- `pub(super) fn foreground(pid: u32) -> Option<usize>` — returns the foreground `HWND` as `usize` when valid and owned by `pid` `[capture.rs:foreground]`
- `pub(super) fn capture(pid: u32, window: usize) -> Result<RgbImage>` — captures one frame from `window` owned by `pid` via Windows Graphics Capture `[capture.rs:capture]`
- Internal helpers: `Apartment` (WinRT `RoUninitialize` RAII guard) and `read_pixels` (D3D11 staging copy + BGRA-to-RGB conversion) `[capture.rs:Apartment]`, `[capture.rs:read_pixels]`

## Invariants
- `foreground` returns `Some` only when `owner == pid && !hwnd.is_invalid()` `[capture.rs:foreground]`.
- `capture` verifies `foreground(pid) == Some(window)` both before initialization and immediately before `StartCapture()`, checks `affinity == 0` via `GetWindowDisplayAffinity` (ignoring its return value), requires positive `size.Width`/`size.Height`, and requires `frame.ContentSize()? == size` `[capture.rs:capture]`.
- Uses a 1-buffer `B8G8R8A8UIntNormalized` free-threaded frame pool with cursor capture disabled and a 2-second `FrameArrived` timeout `[capture.rs:capture]`.
- Once `pool.FrameArrived` registration succeeds, `capture` always calls `RemoveFrameArrived`, `session.Close()`, and `pool.Close()` (ignoring errors); `Apartment` drops to call `RoUninitialize()` on all return paths after `RoInitialize` `[capture.rs:capture]`, `[capture.rs:Apartment]`.
- `read_pixels` verifies staging texture dimensions cover `width x height`, reads rows at `y * mapped.RowPitch`, swizzles BGRA to RGB, calls `Unmap`, and rejects all-black frames (`pixels.iter().any(|&v| v != 0)`) `[capture.rs:read_pixels]`.

## Side Effects
- Calls Win32/WinRT APIs: `GetForegroundWindow`, `GetWindowThreadProcessId`, `RoInitialize(RO_INIT_MULTITHREADED)`/`RoUninitialize`, `GetWindowDisplayAffinity`, `IGraphicsCaptureItemInterop::CreateForWindow`, `D3D11CreateDevice`, `CreateDirect3D11DeviceFromDXGIDevice`, `Direct3D11CaptureFramePool::CreateFreeThreaded`, and `GraphicsCaptureSession` `[capture.rs:foreground]`, `[capture.rs:capture]`.
- Allocates a GPU staging texture, copies captured pixels via `CopyResource`, maps CPU-readable GPU memory with `unsafe` slice read, allocates an RGB buffer, and unmaps `[capture.rs:read_pixels]`.

## Verification
- Run: `cargo test --locked --workspace`
