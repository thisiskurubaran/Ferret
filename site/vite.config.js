import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// GitHub Pages serves the site from a folder named after the repository.
export default defineConfig(({ isSsrBuild }) => ({
  base: "/Ferret/",
  plugins: [react()],
  // The changelog page reads CHANGELOG.md from the project folder.
  server: { fs: { allow: [".."] } },
  // Keep the license notices of GSAP and the others.
  build: isSsrBuild ? { copyPublicDir: false } : { rollupOptions: { input: ["index.html", "changelog/index.html", "terms/index.html", "privacy/index.html"], output: { comments: { legal: true } } } },
}));
