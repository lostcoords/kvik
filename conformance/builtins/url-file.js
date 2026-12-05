// node:url: file URLs.
import url, { fileURLToPath, pathToFileURL } from "node:url";

console.log(fileURLToPath("file:///a/b%20c/d.txt"), pathToFileURL("/a/b c/d.txt").href, pathToFileURL("/a/#?%").href);
console.log(fileURLToPath(new URL("file:///x/y")), url.fileURLToPath === fileURLToPath);
try {
  fileURLToPath("http://a.com/x");
} catch (error) {
  console.log(error.name, error.code, error.message);
}
try {
  fileURLToPath("file://host/x");
} catch (error) {
  console.log(error.name, error.code);
}
console.log(url.URL === URL, url.URLSearchParams === URLSearchParams);
