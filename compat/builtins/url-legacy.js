// node:url: the legacy functions.
import url from "node:url";

console.log(url.format(new URL("https://a.com/p?q#h"), { fragment: false, search: false }));
console.log(url.domainToASCII("español.com"), url.domainToUnicode("xn--espaol-zwa.com"));
const legacy = url.parse("https://u:p@host.com:8080/p/a?x=1#h", true);
console.log(legacy.protocol, legacy.auth, legacy.host, legacy.port, legacy.pathname, legacy.query.x, legacy.hash);
console.log(url.resolve("http://a.com/b/c", "../d"));
