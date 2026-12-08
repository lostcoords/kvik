import { fileURLToPath } from "node:url";
import { defineConfig } from "vitepress";

const website = fileURLToPath(new URL("..", import.meta.url));
const repository = "https://github.com/lostcoords/kvik";
const site = "https://kvik.lostcoords.com";
const siteDescription =
  "kvik is a small, fast JavaScript and TypeScript runtime for Node.js scripts, command-line tools, and terminal apps. Run, test, and compile your tools.";

export default defineConfig({
  srcDir: "../docs",
  srcExclude: ["cli.md", "tui.md", "benchmarks.md"],
  rewrites: { "guide/:page.md": "docs/:page.md" },
  outDir: `${website}/../target/site`,
  cacheDir: `${website}/../target/site-cache`,
  vite: {
    resolve: {
      // Markdown lives outside website/, so resolve Vue from the site dependencies.
      alias: { vue: `${website}/node_modules/vue` },
    },
  },
  lang: "en",
  title: "kvik",
  description: siteDescription,
  appearance: "dark",
  cleanUrls: true,
  sitemap: { hostname: site },
  head: [
    ["meta", { name: "theme-color", content: "#10131a" }],
    ["link", { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" }],
  ],
  transformHead({ pageData, title, description }) {
    if (pageData.isNotFound) return [["meta", { name: "robots", content: "noindex" }]];
    const path = pageData.relativePath.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "");
    const url = `${site}/${path}`;
    const head = [
      ["link", { rel: "canonical", href: url }],
      ["meta", { property: "og:type", content: path ? "article" : "website" }],
      ["meta", { property: "og:site_name", content: "kvik" }],
      ["meta", { property: "og:url", content: url }],
      ["meta", { property: "og:title", content: title }],
      ["meta", { property: "og:description", content: description }],
      ["meta", { property: "og:image", content: `${site}/social.png` }],
      ["meta", { property: "og:image:type", content: "image/png" }],
      ["meta", { property: "og:image:width", content: "1200" }],
      ["meta", { property: "og:image:height", content: "630" }],
      [
        "meta",
        {
          property: "og:image:alt",
          content: "kvik: small and fast JavaScript runtime. Built for Node.js scripts and terminal tools.",
        },
      ],
      ["meta", { name: "twitter:card", content: "summary_large_image" }],
      ["meta", { name: "twitter:title", content: title }],
      ["meta", { name: "twitter:description", content: description }],
      ["meta", { name: "twitter:image", content: `${site}/social.png` }],
      [
        "meta",
        {
          name: "twitter:image:alt",
          content:
            "The kvik cat and wordmark. Small and fast JavaScript runtime. Built for Node.js scripts and terminal tools.",
        },
      ],
    ];
    if (path === "") {
      head.push([
        "script",
        { type: "application/ld+json" },
        JSON.stringify({
          "@context": "https://schema.org",
          "@type": "WebSite",
          name: "kvik",
          url,
          description: siteDescription,
        }),
      ]);
    }
    return head;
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
    },
  },
});
