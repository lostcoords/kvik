import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { benchmark, metrics, runtimes } from "./benchmarks.mjs";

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
  const social = new URL(html.match(/<meta property="og:image" content="([^"]+)"/)[1]);
  assert.equal(social.protocol, "https:", `${path}: social image is an absolute HTTPS URL`);
  assert.equal(social.origin, url.origin, `${path}: social image uses the canonical domain`);
  const image = served(social.pathname);
  assert.ok(image, `${path}: social image is published`);
  const bytes = readFileSync(image);
  assert.equal(bytes.subarray(1, 4).toString(), "PNG", `${path}: social image is a PNG, not an unsupported SVG card`);
  assert.equal(
    Number(html.match(/property="og:image:width" content="(\d+)"/)[1]),
    bytes.readUInt32BE(16),
    `${path}: declared social width matches the image`,
  );
  assert.equal(
    Number(html.match(/property="og:image:height" content="(\d+)"/)[1]),
    bytes.readUInt32BE(20),
    `${path}: declared social height matches the image`,
  );
  assert.ok(
    html.includes(`<meta name="twitter:image" content="${social.href}"`),
    `${path}: X and Open Graph share the same image`,
  );
  assert.match(html, /<meta property="og:image:alt" content="[^"]+"/, `${path}: social image has alternative text`);
  assert.match(html, /<meta name="twitter:card" content="summary_large_image"/, `${path}: X uses the large image card`);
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

assert.deepEqual(
  readFileSync(join(output, "install.sh")),
  readFileSync(join(root, "tools/install.sh")),
  "/install.sh serves the tested installer",
);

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

const transcript = readFileSync(join(output, "benchmarks.txt"), "utf8");
assert.ok(
  transcript.startsWith(
    `Recorded ${benchmark.date} at ${benchmark.commit} (release), ${benchmark.machine.replace(" · ", ", ")}.\n`,
  ),
  "the downloadable record matches the published date, commit, and machine",
);
const versions = transcript.match(/^kvik .*\. Median of (\d+) runs/m);
assert.equal(Number(versions[1]), benchmark.runs, "the downloadable record matches the published run count");
const labels = versions[0].replace(/\. Median.*/, "").split(", ");
for (const label of [
  `kvik ${benchmark.versions.kvik}`,
  `node v${benchmark.versions["Node.js"]}`,
  `bun ${benchmark.versions.Bun}`,
]) {
  assert.ok(labels.includes(label), `the downloadable record has ${label}`);
}
const table = new Map(
  transcript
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
const columns = runtimes.map((runtime) => table.get("Case").indexOf(runtime === "Node.js" ? "Node" : runtime));
assert.ok(!columns.includes(-1), "the record has a column for each published runtime");
assert.deepEqual(table.get("Size MB"), table.get("Case"), "both record tables list the runtimes in one order");
const recorded = new Map([...table].map(([name, cells]) => [name, columns.map((column) => cells[column])]));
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
assert.ok(
  home.includes("<code>curl -fsSL https://kvik.lostcoords.com/install.sh | KVIK_CHANNEL=nightly bash</code>"),
  "the hero install command selects nightly and runs Bash",
);
const websiteData = JSON.parse(home.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/)[1]);
assert.equal(websiteData.url, `${site}/`, "site-name structured data matches the canonical homepage");
assert.ok(
  home.includes(`<meta property="og:site_name" content="${websiteData.name}"`),
  "structured data and sharing metadata identify the same site",
);
const hero = {
  headline: home.match(/<h1[\s>][\s\S]*?<\/h1>/)[0],
  tagline: home.match(/<p class="tagline"[^>]*>([\s\S]*?)<\/p>/)[1],
};
assert.match(hero.headline, /JavaScript[\s\S]*TypeScript/, "the main heading identifies the runtime languages");

/** @param {string} html @returns {string} The visible text of the markup. */
function text(html) {
  return html
    .replace(/<[^>]+>/g, " ")
    .replaceAll("&amp;", "&")
    .replace(/\s+/g, " ")
    .trim();
}

const card = readFileSync(join(website, "images/social.svg"), "utf8");
for (const name of ["headline", "tagline"]) {
  assert.equal(
    text(card.match(new RegExp(`<text class="${name}"[^>]*>([\\s\\S]*?)</text>`))[1]),
    text(hero[name]),
    `the social card and the homepage share the ${name}`,
  );
}
const detailed = readFileSync(join(output, "docs/benchmarks.html"), "utf8");
const pattern = /<figure class="benchmark-chart" data-metric="([^"]+)" data-workload="([^"]+)">([\s\S]*?)<\/figure>/g;
const homeCharts = [...home.matchAll(pattern)];
const detailCharts = [...detailed.matchAll(pattern)];
assert.deepEqual(
  homeCharts.map((match) => `${match[2]} ${match[1]}`),
  ["hello (JS) elapsed", "hello (JS) memory", "Runtime binary size"],
  "homepage charts show the JavaScript hello world and the binary size, without client JavaScript",
);
const copy = text(
  home
    .replace(/<figure class="benchmark-chart"[\s\S]*?<\/figure>/g, "")
    .replace(/<p class="benchmark-caption">[\s\S]*?<\/p>/g, ""),
);
for (const word of ["Node.js", "Deno", "coming soon"]) {
  assert.ok(!copy.includes(word), `the homepage copy does not mention ${word}`);
}
assert.deepEqual(
  detailCharts.map((match) => match[2]).sort(),
  [...benchmark.cases, ...benchmark.sizes].map((result) => result.name).sort(),
  "the detailed graphs include every recorded workload and binary, including slower and unmeasured results",
);
for (const [, metric, workload, figure] of [...homeCharts, ...detailCharts]) {
  const title = figure.match(/<strong>([^<]+)<\/strong>/)[1];
  const measurement = metrics[metric];
  const result = (metric === "size" ? benchmark.sizes : benchmark.cases).find((result) => result.name === workload);
  assert.ok(result, `${title}: chart describes a recorded workload`);
  const measured = metric === "size" ? result.values : result.values.map((value) => value[measurement.column]);
  const values = [...figure.matchAll(/class="benchmark-value">([^<]+)</g)].map((match) => match[1]);
  assert.deepEqual(
    values,
    measured.map((value) => (value === null ? "Not measured" : `${value.toFixed(1)} ${measurement.unit}`)),
    `${title}: chart values match its workload and metric; missing data is not zero`,
  );
  assert.ok(figure.includes(`${measurement.label} · lower is better`), `${title}: measurement is explicit`);
  assert.equal(
    (figure.match(/class="benchmark-bar"/g) ?? []).length,
    measured.filter((value) => value !== null).length,
    `${title}: unmeasured results have no bar`,
  );
}
console.log(
  `Site check passed: ${pages.length} pages, ${links} internal links and assets, recorded benchmark values, and ${homeCharts.length + detailCharts.length} server-rendered charts.`,
);
