import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { benchmark, runtimes } from "./benchmarks.mjs";

const website = fileURLToPath(new URL(".", import.meta.url));
const root = resolve(website, "..");
const output = join(root, "target/site");
const site = "https://kvik.lostcoords.com";

/** @param {string} directory @returns {string[]} All files below the directory. */
function files(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? files(path) : [path];
  });
}

/** @param {string} path @returns {string | undefined} The file served by GitHub Pages, including clean URLs. */
function served(path) {
  const clean = decodeURIComponent(path).replace(/^\//, "");
  return [clean, `${clean}.html`, join(clean, "index.html")]
    .map((candidate) => join(output, candidate))
    .find((candidate) => existsSync(candidate) && statSync(candidate).isFile());
}

const pages = files(output).filter((path) => path.endsWith(".html") && !path.endsWith("404.html"));
let links = 0;
for (const file of pages) {
  const html = readFileSync(file, "utf8");
  const path = relative(output, file)
    .replace(/(^|\/)index\.html$/, "$1")
    .replace(/\.html$/, "");
  const url = new URL(`/${path}`, site);
  assert.equal(html.match(/<h1[\s>]/g)?.length, 1, `${path}: one main heading`);
  assert.ok(
    html.includes(`<link rel="canonical" href="${url.href}"`),
    `${path}: canonical matches the published route`,
  );
  assert.ok(html.includes(`<meta property="og:url" content="${url.href}"`), `${path}: share URL matches the route`);
  assert.match(html, /<meta name="description" content="[^"]+"/, `${path}: description exists`);
  for (const [, href] of html.matchAll(/(?:href|src)="([^"\s]+)"/g)) {
    const target = new URL(href.replaceAll("&amp;", "&"), url);
    if (target.origin !== url.origin) continue;
    const resolved = served(target.pathname);
    assert.ok(resolved, `${path}: ${href} resolves`);
    if (target.hash && resolved.endsWith(".html")) {
      const anchor = decodeURIComponent(target.hash.slice(1));
      const ids = [...readFileSync(resolved, "utf8").matchAll(/ id="([^"]+)"/g)].map((match) => match[1]);
      assert.ok(ids.includes(anchor), `${path}: ${href} has its anchor`);
    }
    links += 1;
  }
}

for (const name of readdirSync(join(root, "docs/public/examples"))) {
  assert.deepEqual(
    readFileSync(join(output, "examples", name)),
    readFileSync(join(root, "docs/public/examples", name)),
    `${name}: downloadable example matches the source`,
  );
}

const sitemap = readFileSync(join(output, "sitemap.xml"), "utf8");
for (const [, href] of sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)) {
  const url = new URL(href);
  assert.equal(url.origin, site, "sitemap uses the canonical domain");
  assert.ok(served(url.pathname), `${href}: sitemap route exists`);
  assert.ok(!url.pathname.startsWith("/guide/"), `${href}: source routes are not published`);
}
for (const path of ["cli", "tui", "benchmarks"]) {
  assert.equal(served(`/${path}`), undefined, "design notes are not public pages");
}
assert.match(readFileSync(join(output, "404.html"), "utf8"), /name="robots" content="noindex"/);
assert.ok(readFileSync(join(output, "robots.txt"), "utf8").includes(`${site}/sitemap.xml`));

const recorded = new Map(
  readFileSync(join(website, "benchmarks.txt"), "utf8")
    .split("\n")
    .filter((line) => line.startsWith("| "))
    .map((line) => {
      const cells = line
        .split("|")
        .slice(1, -1)
        .map((cell) => cell.trim());
      return [cells[0], cells.slice(1)];
    }),
);
assert.deepEqual(
  recorded.get("Case"),
  runtimes.map((runtime) => (runtime === "Node.js" ? "Node" : runtime)),
);
for (const result of benchmark.cases) {
  assert.equal(result.values.length, runtimes.length, `${result.name}: one result per runtime`);
  assert.deepEqual(
    result.values.map((values) => values.map((value) => value.toFixed(1)).join(" / ")),
    recorded.get(result.name),
    `${result.name}: published data matches the recorded workload`,
  );
}
for (const result of benchmark.sizes) {
  assert.deepEqual(
    result.values.map((value) => (value === null ? "-" : value.toFixed(1))),
    recorded.get(result.name),
    `${result.name}: published sizes match the recorded binaries`,
  );
}

const home = readFileSync(join(output, "index.html"), "utf8");
assert.equal((home.match(/class="benchmark-chart"/g) ?? []).length, 3, "charts render without client JavaScript");
const results = [
  ...benchmark.cases.map((result) => ({
    title: result.title,
    values: result.values.map((value) => value[0]),
    unit: "ms",
  })),
  ...benchmark.sizes.map((result) => ({ ...result, unit: "MiB" })),
];
for (const [, figure] of home.matchAll(/<figure class="benchmark-chart">([\s\S]*?)<\/figure>/g)) {
  const title = figure.match(/<strong>([^<]+)<\/strong>/)[1];
  const result = results.find((result) => result.title === title);
  assert.ok(result, `${title}: chart describes a recorded workload`);
  const values = [...figure.matchAll(/class="benchmark-value">([^<]+)</g)].map((match) => match[1]);
  assert.deepEqual(
    values,
    result.values.map((value) => `${value.toFixed(1)} ${result.unit}`),
    `${title}: chart values match its title`,
  );
}
console.log(
  `Site check passed: ${pages.length} pages, ${links} internal links and assets, recorded benchmark values, and downloadable examples.`,
);
