import { defineConfig } from "astro/config";

// The BotBook shell. URLs stay flat (`/lite/en/00-start-here/what-gb-lite-is.html`)
// so the Astro edition can replace an mdBook build without breaking links.
export default defineConfig({
  site: "https://docs.generalbots.org",
  build: {
    format: "file",
  },
  markdown: {
    shikiConfig: {
      themes: {
        light: "github-light",
        dark: "github-dark",
      },
      wrap: true,
    },
  },
  devToolbar: {
    enabled: false,
  },
});
