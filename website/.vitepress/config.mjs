import { cpSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitepress";

const website = fileURLToPath(new URL("..", import.meta.url));
const repository = "https://github.com/lostcoords/kvik";
const site = "https://kvik.lostcoords.com";

export default defineConfig({
  srcDir: "../docs",
  srcExclude: ["cli.md", "tui.md", "benchmarks.md"],
  rewrites: { "guide/:page.md": "docs/:page.md" },
  outDir: `${website}/../target/site`,
  cacheDir: `${website}/../target/site-cache`,
  vite: {
    resolve: {
      alias: { vue: `${website}/node_modules/vue` },
    },
  },
  lang: "en",
  title: "kvik",
  description: "A small JavaScript and TypeScript runtime for command-line tools and terminal interfaces.",
  appearance: "dark",
  cleanUrls: true,
  sitemap: { hostname: site },
  head: [
    ["meta", { name: "theme-color", content: "#101210" }],
    ["link", { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" }],
  ],
  transformHead({ pageData, title, description }) {
    if (pageData.isNotFound) return [["meta", { name: "robots", content: "noindex" }]];
    const path = pageData.relativePath.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "");
    const url = `${site}/${path}`;
    return [
      ["link", { rel: "canonical", href: url }],
      ["meta", { property: "og:type", content: path ? "article" : "website" }],
      ["meta", { property: "og:site_name", content: "kvik" }],
      ["meta", { property: "og:url", content: url }],
      ["meta", { property: "og:title", content: title }],
      ["meta", { property: "og:description", content: description }],
      ["meta", { name: "twitter:card", content: "summary" }],
    ];
  },
  buildEnd({ outDir }) {
    cpSync(`${website}/../docs/guide/examples`, `${outDir}/examples`, { recursive: true });
    writeFileSync(`${outDir}/robots.txt`, `User-agent: *\nSitemap: ${site}/sitemap.xml\n`);
  },
  themeConfig: {
    siteTitle: "kvik",
    logo: { src: "/logo.svg", alt: "" },
    nav: [
      { text: "Docs", link: "/docs/get-started", activeMatch: "^/docs/(?!benchmarks)" },
      { text: "Benchmarks", link: "/docs/benchmarks" },
    ],
    sidebar: [
      {
        text: "Start here",
        items: [
          { text: "Get started", link: "/docs/get-started" },
          { text: "Command line", link: "/docs/cli" },
        ],
      },
      {
        text: "Build with kvik",
        items: [
          { text: "Runtime & APIs", link: "/docs/runtime" },
          { text: "Terminal interfaces", link: "/docs/tui" },
          { text: "Benchmarks", link: "/docs/benchmarks" },
        ],
      },
    ],
    search: { provider: "local" },
    outline: [2, 3],
    socialLinks: [{ icon: "github", link: repository }],
    editLink: { pattern: `${repository}/edit/site/docs/:path`, text: "Edit this page on GitHub" },
    footer: {
      message:
        'Built by <a href="https://lostcoords.com">LOST COORDS</a>. Released under the <a href="https://github.com/lostcoords/kvik/blob/main/LICENSE.md">MIT License</a>.',
      copyright: "kvik is pre-release. APIs may change.",
    },
  },
});
