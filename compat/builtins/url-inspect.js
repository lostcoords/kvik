// How console.log prints a URL.
const url = new URL("https://u:p@a.com:81/p?q=1#h");
console.log(url);
console.log([url.searchParams]);
