// Promise.all, allSettled, race, any, withResolvers.
const delay = (ms, value, fail) =>
  new Promise((resolve, reject) => setTimeout(() => (fail ? reject(new Error(value)) : resolve(value)), ms));
console.log(JSON.stringify(await Promise.all([delay(30, "a"), 2, delay(5, "c")])));
console.log(
  JSON.stringify(
    await Promise.allSettled([delay(1, "ok"), delay(2, "bad", true)]).then((list) =>
      list.map((item) => [item.status, item.value ?? item.reason.message]),
    ),
  ),
);
console.log(await Promise.race([delay(200, "slow"), delay(5, "fast")]));
console.log(await Promise.any([delay(5, "no", true), delay(40, "yes")]));
try {
  await Promise.any([delay(1, "x", true)]);
} catch (error) {
  console.log(error.name, error.message, error.errors.length);
}
try {
  await Promise.all([delay(5, "first", true), delay(60, "second", true)]);
} catch (error) {
  console.log(error.message);
}
const deferred = Promise.withResolvers();
setTimeout(() => deferred.resolve("resolved"), 1);
console.log(await deferred.promise);
console.log(await Promise.try(() => "try"), await Promise.resolve(1).finally(() => 2));
