const text = "x".repeat(1 << 20);
await Deno.writeTextFile("out-deno.txt", text);
let total = 0;
for (let i = 0; i < 50; i++) total += (await Deno.readTextFile("out-deno.txt")).length;
console.log(total);
