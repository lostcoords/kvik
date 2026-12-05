// zod: validate data with a schema.
import { z } from "zod";

const schema = z.object({
  name: z.string().min(2),
  age: z.number().int().optional(),
  tags: z.array(z.string()).default([]),
});
console.log(JSON.stringify(schema.parse({ name: "kvik" })));
const failure = schema.safeParse({ name: "x", age: 1.5 });
console.log(failure.success, JSON.stringify(failure.error.issues.map((issue) => [issue.code, issue.path.join(".")])));
console.log(
  JSON.stringify(z.string().email().safeParse("a@b.c").success),
  JSON.stringify(z.enum(["a", "b"]).safeParse("c").success),
);
