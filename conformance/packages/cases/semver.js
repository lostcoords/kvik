// semver: parse, compare, and match ranges.
import semver from "semver";

console.log(semver.valid("1.2.3"), semver.valid("nope"), semver.coerce("v2.5"), semver.clean(" =v1.2.3 "));
console.log(
  semver.gt("1.2.3", "1.2.0"),
  semver.satisfies("1.5.0", "^1.2.0"),
  semver.satisfies("2.0.0", "~1.2"),
  semver.lt("1.0.0-alpha", "1.0.0"),
);
console.log(semver.inc("1.2.3", "minor"), semver.inc("1.2.3", "prerelease", "beta"), semver.diff("1.2.3", "1.3.0"));
console.log(
  semver.maxSatisfying(["1.0.0", "1.5.0", "2.0.0"], "^1.0.0"),
  JSON.stringify(["2.0.0", "1.0.0", "1.10.0"].sort(semver.compare)),
);
console.log(
  semver.minVersion(">=1.2.3 <2").version,
  new semver.Range("1.x || >=3").test("3.1.0"),
  semver.parse("1.2.3-rc.1+build").prerelease,
);
