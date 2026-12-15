import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const page = name => fileURLToPath(new URL("ui/" + name, import.meta.url));

export default defineConfig({
  root: "ui",
  base: "./",
  plugins: [tailwindcss()],
  esbuild: { jsx: "automatic" },
  build: {
    license: { fileName: "licenses.md" },
    rollupOptions: { input: { main: page("index.html"), reference: page("reference.html") } },
  },
});
