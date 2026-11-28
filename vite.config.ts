import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

/**
 * The Content-Security-Policy of `src-tauri/tauri.conf.json` as a header value. Tauri adds it only to
 * its own asset protocol (release builds); in `tauri dev` the pages come from this server, so the
 * same policy is sent from here. One source of truth.
 */
function tauriCsp(): string {
  const path = fileURLToPath(new URL("./src-tauri/tauri.conf.json", import.meta.url));
  const conf = JSON.parse(readFileSync(path, "utf-8")) as { app?: { security?: { csp?: Record<string, string> } } };
  const csp = conf.app?.security?.csp;
  if (!csp) throw new Error(`no app.security.csp in ${path}`);
  return Object.entries(csp)
    .map(([name, value]) => `${name} ${value}`)
    .join("; ");
}

const headers = { "Content-Security-Policy": tauriCsp() };
// `vite` (dev) only: React's fast refresh puts a small inline script into each page. The built app keeps
// the strict policy (no inline scripts there).
const devHeaders = { "Content-Security-Policy": tauriCsp().replace("script-src 'self'", "script-src 'self' 'unsafe-inline'") };
const page = (name: string): string => fileURLToPath(new URL(`./${name}.html`, import.meta.url));

// Tauri expects a fixed port: fail if it is taken instead of moving.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1431, strictPort: true, host: "127.0.0.1", headers: devHeaders, watch: { ignored: ["**/src-tauri/**"] } },
  preview: { headers },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: "chrome120",
    minify: !process.env.TAURI_ENV_DEBUG ? "oxc" : false,
    sourcemap: false,
    outDir: "dist",
    rollupOptions: { input: { index: page("index"), ring: page("ring") } },
  },
});
