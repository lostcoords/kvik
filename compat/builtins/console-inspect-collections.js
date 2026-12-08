// How console.log prints Map, Set, typed arrays, and weak collections.
console.log(
  new Map(),
  new Set(),
  new Map([
    ["a", 1],
    [{ k: 1 }, [1, 2]],
  ]),
  new Set([1, "two", [3]]),
);
console.log(new WeakMap(), new WeakSet(), new WeakRef({}));
console.log(new Uint8Array([1, 2, 3]), new Float64Array(2), new Int16Array(0), new BigInt64Array(1));
console.log(new ArrayBuffer(4), new DataView(new ArrayBuffer(2)), new SharedArrayBuffer(2));
console.log(new Map([[1, new Map([[2, new Map([[3, new Map()]])]])]]));
console.log([...new Map([[1, 2]]).entries()], new Map([[1, 2]]).keys(), new Set([1]).values(), [1][Symbol.iterator]());
console.log(Promise.resolve(1), Promise.reject(new Error("x")).catch(() => {}) && 0, new Promise(() => {}));
console.log([new Uint8Array(200)].length, new Uint8Array(200));
