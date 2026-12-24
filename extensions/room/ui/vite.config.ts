// The page is one ES module, `room.js`, which the executable embeds
// (src/http.rs). React and the core's shared module are not in it: the core's
// import map resolves them to the front's.
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const SHARED_MODULE = "@pdo/extension-ui";

export default defineConfig(({ command }) => ({
  plugins: [react(), tailwindcss()],
  // A browser has no `process`. Not under Vitest: `act` needs React's
  // development build.
  define: command === "build" ? { "process.env.NODE_ENV": JSON.stringify("production") } : {},
  build: {
    lib: { entry: "src/index.tsx", formats: ["es"], fileName: () => "room.js" },
    rollupOptions: { external: ["react", "react-dom", "react/jsx-runtime", "react-dom/client", SHARED_MODULE] },
    minify: true,
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    alias: { [SHARED_MODULE]: fileURLToPath(new URL("./src/test/extensionUi.tsx", import.meta.url)) },
    css: false,
    testTimeout: 30_000,
  },
}));
