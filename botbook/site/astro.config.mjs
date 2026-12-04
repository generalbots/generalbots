import { defineConfig } from "astro/config";

// The BotBook shell. URLs stay flat (`/lite/en/00-start-here/what-gb-lite-is.html`)
// so the Astro edition can replace an mdBook build without breaking links.
export default defineConfig({
  site: "https://docs.generalbots.org",
  build: {
    format: "file",
  },
  markdown: {
    // The recovered reference has ~766 pages of BASIC and shell fences; Shiki
    // resolving every unknown info string dominated the build. Code stays mono
    // and copyable, styled by the design system instead.
    syntaxHighlight: false,
  },
  devToolbar: {
    enabled: false,
  },
});
