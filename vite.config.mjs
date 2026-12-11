import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
  root: "ui",
  base: "./",
  plugins: [tailwindcss()],
  esbuild: { jsx: "automatic" },
  build: { license: { fileName: "licenses.md" } },
});
