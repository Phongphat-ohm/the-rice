import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(({ mode }) => {
  const isWeb = mode === "web";
  const apiProxyTarget = process.env.VITE_API_PROXY_TARGET || "http://127.0.0.1:8080";

  return {
    plugins: [react(), tailwindcss()],
    clearScreen: false,
    define: isWeb
      ? {
          "import.meta.env.VITE_APP_TARGET": JSON.stringify("web"),
        }
      : undefined,
    build: {
      outDir: isWeb ? "dist-web" : "dist",
      rollupOptions: {
        output: {
          manualChunks: {
            "vendor-react": ["react", "react-dom", "lucide-react"],
            "vendor-charts": ["recharts"],
            "vendor-excel": ["xlsx"],
            "vendor-pdf": ["pdfmake"],
            "vendor-swal": ["sweetalert2"],
          },
        },
      },
    },
    server: isWeb
      ? {
          port: 5173,
          strictPort: false,
          host: true,
          proxy: {
            "/api": {
              target: apiProxyTarget,
              changeOrigin: true,
            },
            "/health": {
              target: apiProxyTarget,
              changeOrigin: true,
            },
          },
        }
      : {
          port: 1420,
          strictPort: true,
          host: host || false,
          hmr: host
            ? {
                protocol: "ws",
                host,
                port: 1421,
              }
            : undefined,
          watch: {
            ignored: ["**/src-tauri/**"],
          },
        },
  };
});
