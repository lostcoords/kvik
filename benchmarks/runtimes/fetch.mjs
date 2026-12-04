let total = 0;
for (let i = 0; i < 100; i++) total += (await (await fetch("http://127.0.0.1:8765/")).text()).length;
console.log(total);
