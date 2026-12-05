// uuid: generate, validate, and parse ids.
import { NIL, parse, v4, v5, v7, validate, version } from "uuid";

console.log(validate(v4()), validate("nope"), version(v4()), version(v7()), NIL);
console.log(v5("name", v5.DNS), JSON.stringify([...parse(NIL)]).length);
