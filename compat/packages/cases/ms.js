// ms: convert between durations and milliseconds.
import ms from "ms";

console.log(ms("2 days"), ms("1h"), ms("1.5m"), ms(60_000), ms(2 * 60_000, { long: true }), ms(500), ms("nope"));
