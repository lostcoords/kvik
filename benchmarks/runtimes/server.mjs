import { createServer } from "node:http";
createServer((request, response) => { response.end("hello from the server"); }).listen(8765, "127.0.0.1");
