# kvik website

VitePress builds the public Markdown in `../docs/index.md` and `../docs/guide/`. Downloadable examples live in `../docs/public/examples/`. The older design notes in `../docs/` are not published. Generated pages and caches live in `../target/`.

```sh
mise run site        # http://127.0.0.1:5173
mise run site-check  # installer tests, format, example types, build, links, and benchmarks
```

The production build publishes `../tools/install.sh` at `/install.sh`. The installer defaults to stable releases; `KVIK_CHANNEL=nightly` selects the existing nightly archives. Both channels use `SHA256SUMS`. The site commands explicitly select nightly until a stable release exists. `install.test.mjs` tests the shell script with isolated downloads and home folders; `check.mjs` checks that the published script matches the tested source.

The build uses Node only as website tooling. kvik itself does not require Node.

## Deployment

The draft deploys from the `site` branch through `.github/workflows/site.yml`. Pull requests build and check without deploying.

To publish the draft:

1. Push `site` to GitHub.
2. Set repository Settings → Pages → Source to **GitHub Actions**.
3. Set the custom domain to **kvik.lostcoords.com** in those settings. A `CNAME` artifact alone does not configure an Actions deployment.
4. Allow `site` to deploy to the `github-pages` environment if its branch policy is restricted.
5. Apply the DNS-only CNAME in `lostcoords-infra/terraform/cloudflare-dns.tf`, pointing `kvik.lostcoords.com` to `lostcoords.github.io`. Configure the Pages domain before adding DNS.
6. Run the Site workflow and enable **Enforce HTTPS** when GitHub issues its certificate.

The site uses `/` as its base path for the custom domain, not `/kvik/`.

When the copy is ready, change the workflow's push branch and both deployment conditions from `site` to `main`. Change the edit-link branch in `.vitepress/config.mjs` too, then merge into `main`.

## Benchmarks

`benchmarks.mjs` is the dataset for both the homepage charts and the detailed benchmark page. The site shows kvik, Bun, and Node.js; the raw record also has Deno. `../docs/public/benchmarks.txt` retains the measured output; the site check compares the published numbers with it. CI builds the site but does not rerun benchmarks.

To refresh the data:

1. Run `mise run bench-runtimes` on an otherwise quiet machine.
2. Keep the output in `docs/public/benchmarks.txt`, with the commit, date, machine, and load.
3. Update `website/benchmarks.mjs` from that output.
4. Run `mise run site-check`.

All bars start at zero. Each chart has its own scale. Size and memory are MiB, even though the runner currently labels them MB.

## Social preview

`images/social.svg` is the editable source for `../docs/public/social.png`. It loads IBM Plex from `node_modules`, so run `npm ci` first. It repeats the homepage headline and tagline; the site check fails when they differ. Rasterize it at 1200×630 after changing the artwork or text, for example with headless Chrome:

```sh
chrome-headless-shell --headless --default-background-color=10131aff --window-size=1200,630 \
  --screenshot=docs/public/social.png "file://$PWD/website/images/social.svg"
```

The site check verifies that the published PNG and its Open Graph dimensions agree.
