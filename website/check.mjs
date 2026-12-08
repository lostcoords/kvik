import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { benchmark, runtimes } from "./benchmarks.mjs";

const website = fileURLToPath(new URL(".", import.meta.url));
const root = resolve(website, "..");
const output = join(root, "target/site");
const site = "https://kvik.lostcoords.com";

execFileSync("mise", ["exec", "--", "biome", "check", "website", "docs/guide/examples"], {
  cwd: root,
  stdio: "inherit",
});
execFileSync("mise", ["exec", "--", "tsc", "-p", "docs/tsconfig.json"], { cwd: root, stdio: "inherit" });
execFileSync(join(website, "node_modules/.bin/vitepress"), ["build"], { cwd: website, stdio: "inherit" });

/** Return all files below a directory. */
function files(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? files(path) : [path];
  });
}

/** Resolve a URL path as GitHub Pages does, including clean URLs. */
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

for (const name of readdirSync(join(root, "docs/guide/examples"))) {
  assert.deepEqual(
    readFileSync(join(output, "examples", name)),
    readFileSync(join(root, "docs/guide/examples", name)),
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

const recorded = readFileSync(join(website, "benchmarks.txt"), "utf8")
  .split("\n")
  .filter((line) => line.startsWith("| ") && !line.startsWith("| ---"));
for (const [index, result] of benchmark.cases.entries()) {
  const cells = recorded[index + 1]
    .split("|")
    .slice(2, -1)
    .map((cell) => cell.trim());
  assert.equal(result.values.length, runtimes.length, `${result.name}: one result per runtime`);
  assert.deepEqual(
    result.values.map((values) => values.map((value) => value.toFixed(1)).join(" / ")),
    cells,
  );
}
for (const [index, result] of benchmark.sizes.entries()) {
  const cells = recorded[benchmark.cases.length + 2 + index]
    .split("|")
    .slice(2, -1)
    .map((cell) => cell.trim());
  assert.deepEqual(
    result.values.map((value) => (value === null ? "-" : value.toFixed(1))),
    cells,
  );
}

const home = readFileSync(join(output, "index.html"), "utf8");
assert.equal((home.match(/class="benchmark-chart"/g) ?? []).length, 3, "charts render without client JavaScript");
assert.ok(home.includes("Runtime binary size"), "size chart renders on the homepage");
console.log(
  `Site check passed: ${pages.length} pages, ${links} internal links and assets, recorded benchmark values, and downloadable examples.`,
);
