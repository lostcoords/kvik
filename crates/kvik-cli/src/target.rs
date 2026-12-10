//! `kvik compile --target <name>`: the kvik binary of another platform, from the GitHub release of this version. A
//! download is checked against the `SHA256SUMS` of the release and kept in the cache, so a later compile needs no
//! network. A development build has no release, and gives an error that names `--target-binary`.

use std::path::{Path, PathBuf};

use kvik::sha256_hex;
use kvik_http::http::header::LOCATION;
use kvik_http::http::{HeaderValue, Method, StatusCode};
use kvik_http::{Client, Request};

/// The releases of kvik, each one below its tag. `KVIK_RELEASES` replaces it, for a mirror.
const RELEASES: &str = "https://github.com/lostcoords/kvik/releases/download";

/// Each name of `--target`, and the Rust target of its binary.
const TARGETS: [(&str, &str); 4] = [
    ("linux-x64", "x86_64-unknown-linux-gnu"),
    ("linux-arm64", "aarch64-unknown-linux-gnu"),
    ("darwin-x64", "x86_64-apple-darwin"),
    ("darwin-arm64", "aarch64-apple-darwin"),
];

/// The redirects that a download follows: GitHub sends each release file from another host.
const REDIRECTS: usize = 5;

/// The largest file that a download takes, far above a kvik binary.
const LARGEST: usize = 256 << 20;

/// The kvik binary of the target `name`, in the version of this kvik: from the cache, else downloaded into it.
pub(crate) async fn binary(name: &str) -> Result<PathBuf, String> {
    let triple = triple(name)?;
    let tag = release_tag(env!("CARGO_PKG_VERSION"))?;
    let cache = kvik::cache_folder()
        .ok_or("cannot find a cache folder for the target: set HOME, or an absolute XDG_CACHE_HOME")?
        .join("targets");
    let (releases, folder) = match std::env::var("KVIK_RELEASES") {
        Ok(mirror) => {
            let folder = cache.join(format!("mirror-{}", &sha256_hex(mirror.as_bytes())[..16]));
            (mirror, folder)
        }
        Err(_) => (RELEASES.to_owned(), cache),
    };
    fetch(&format!("{releases}/{tag}"), triple, &folder.join(&tag)).await
}

/// The Rust target of the `--target` name `name`.
fn triple(name: &str) -> Result<&'static str, String> {
    TARGETS
        .iter()
        .find(|(target, _)| *target == name)
        .map(|(_, triple)| *triple)
        .ok_or_else(|| {
            let names: Vec<&str> = TARGETS.iter().map(|(target, _)| *target).collect();
            format!("--target {name:?} is no target: give one of {}", names.join(", "))
        })
}

/// The tag of the release of the kvik `version`; a development build has none.
fn release_tag(version: &str) -> Result<String, String> {
    if version.contains("-dev") {
        return Err(format!(
            "kvik {version} is a development build, and only a release downloads a target: give --target-binary \
             with a kvik binary of the same engine"
        ));
    }
    Ok(format!("v{version}"))
}

/// The binary `kvik-<triple>` of the release at `release`, kept in `folder`: the kept one, else a download that matches
/// its line in the `SHA256SUMS` of the release.
async fn fetch(release: &str, triple: &str, folder: &Path) -> Result<PathBuf, String> {
    let name = format!("kvik-{triple}");
    let kept = folder.join(&name);
    if kept.is_file() {
        return Ok(kept);
    }
    let client = Client::new(HeaderValue::from_static(concat!("kvik/", env!("CARGO_PKG_VERSION"))));
    let sums = download(&client, &format!("{release}/SHA256SUMS")).await?;
    let sum = String::from_utf8_lossy(&sums)
        .lines()
        .find_map(|line| {
            let (sum, file) = line.split_once("  ")?;
            (file == name).then(|| sum.to_owned())
        })
        .ok_or_else(|| format!("the SHA256SUMS of {release} has no {name}"))?;
    let bytes = download(&client, &format!("{release}/{name}")).await?;
    if sha256_hex(&bytes) != sum.to_ascii_lowercase() {
        return Err(format!("{release}/{name} does not match its line in SHA256SUMS"));
    }

    std::fs::create_dir_all(folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let partial = folder.join(format!(".{name}.{}.partial", std::process::id()));
    std::fs::write(&partial, &bytes)
        .and_then(|()| std::fs::rename(&partial, &kept))
        .map_err(|error| {
            _ = std::fs::remove_file(&partial);
            format!("cannot write {}: {error}", kept.display())
        })?;
    Ok(kept)
}

/// The body of a `GET` of `url`, after each redirect; a redirect from `https` to another scheme is refused.
async fn download(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let mut url = url.to_owned();
    for _ in 0..=REDIRECTS {
        let mut response = client
            .send(Request::new(Method::GET, &url))
            .await
            .map_err(|error| format!("cannot download {url}: {error}"))?;
        if response.status.is_redirection() {
            let next = response
                .headers
                .get(LOCATION)
                .and_then(|location| location.to_str().ok())
                .filter(|location| location.starts_with("https://") || location.starts_with("http://"))
                .ok_or_else(|| format!("{url} redirects without an absolute location"))?;
            if url.starts_with("https://") && !next.starts_with("https://") {
                return Err(format!("{url} redirects from https to {next}"));
            }
            url = next.to_owned();
            continue;
        }
        if response.status == StatusCode::NOT_FOUND {
            return Err(format!("{url} does not exist: is the release published?"));
        }
        if response.status != StatusCode::OK {
            return Err(format!("cannot download {url}: the server answers {}", response.status));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.body.chunk().await {
            body.extend_from_slice(&chunk.map_err(|error| format!("cannot download {url}: {error}"))?);
            if body.len() > LARGEST {
                return Err(format!("{url} is larger than {} MiB", LARGEST >> 20));
            }
        }
        return Ok(body);
    }
    Err(format!("{url} redirects more than {REDIRECTS} times"))
}

#[cfg(test)]
mod tests {
    use kvik::sha256_hex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::{fetch, release_tag, triple};

    /// The `SHA256SUMS` line of `bytes` as the file `name`.
    fn sum_line(bytes: &[u8], name: &str) -> String {
        format!("{}  {name}\n", sha256_hex(bytes))
    }

    /// A release at `http://127.0.0.1:<port>/v1` with `sums` as its `SHA256SUMS` and `binary` as `kvik-x`, which it
    /// sends through a redirect, as GitHub does. It serves `requests` requests, then stops.
    async fn release(sums: String, binary: &'static [u8], requests: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let base = address.clone();
        tokio::task::spawn_local(async move {
            for _ in 0..requests {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(stream.read_u8().await.unwrap());
                }
                let path = String::from_utf8(head).unwrap().split(' ').nth(1).unwrap().to_owned();
                let (status, location, body) = match path.as_str() {
                    "/v1/SHA256SUMS" => ("200 OK", String::new(), sums.clone().into_bytes()),
                    "/v1/kvik-x" => ("302 Found", format!("location: {base}/storage/kvik-x\r\n"), Vec::new()),
                    "/storage/kvik-x" => ("200 OK", String::new(), binary.to_vec()),
                    _ => ("404 Not Found", String::new(), Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\n{location}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).await.unwrap();
                stream.write_all(&body).await.unwrap();
            }
        });
        format!("{address}/v1")
    }

    #[tokio::test(flavor = "local")]
    async fn a_target_is_downloaded_once_through_its_redirect_and_kept() {
        let folder = kvik_core::testing::folder("a_target_is_downloaded_once");
        let sums = sum_line(b"other", "kvik-xy") + &sum_line(b"the binary", "kvik-x");
        let url = release(sums, b"the binary", 3).await;

        let first = fetch(&url, "x", &folder).await.unwrap();
        let again = fetch(&url, "x", &folder).await.unwrap();

        assert_eq!(first, folder.join("kvik-x"));
        assert_eq!(again, first);
        assert_eq!(std::fs::read(&first).unwrap(), b"the binary");
    }

    #[tokio::test(flavor = "local")]
    async fn a_download_that_does_not_match_its_sum_is_refused_and_not_kept() {
        let folder = kvik_core::testing::folder("a_download_that_does_not_match_its_sum");
        let url = release(sum_line(b"the binary", "kvik-x"), b"a changed binary", 3).await;

        let error = fetch(&url, "x", &folder).await.unwrap_err();

        assert_eq!(error, format!("{url}/kvik-x does not match its line in SHA256SUMS"));
        assert!(!folder.join("kvik-x").exists());
    }

    #[tokio::test(flavor = "local")]
    async fn a_release_without_the_line_of_the_target_is_refused() {
        let folder = kvik_core::testing::folder("a_release_without_the_line_of_the_target");
        let url = release(sum_line(b"the binary", "kvik-xy"), b"the binary", 1).await;

        let error = fetch(&url, "x", &folder).await.unwrap_err();

        assert_eq!(error, format!("the SHA256SUMS of {url} has no kvik-x"));
    }

    #[test]
    fn only_a_release_build_names_a_release_and_a_target_is_one_of_four() {
        assert_eq!(release_tag("0.1.0"), Ok("v0.1.0".to_owned()));
        assert!(release_tag("0.2.0-dev").unwrap_err().contains("is a development build"));
        assert_eq!(triple("darwin-arm64"), Ok("aarch64-apple-darwin"));
        assert_eq!(
            triple(""),
            Err("--target \"\" is no target: give one of linux-x64, linux-arm64, darwin-x64, darwin-arm64".to_owned())
        );
    }
}
