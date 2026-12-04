const data = Array.from({ length: 10000 }, (_, i) => ({ id: i, name: "item " + i, tags: ["a", "b", "c"], score: i * 1.5 }));
let size = 0;
for (let i = 0; i < 20; i++) size += JSON.parse(JSON.stringify(data)).length;
console.log(size);
