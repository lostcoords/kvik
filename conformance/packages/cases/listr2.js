// listr2: run two tasks with the simple renderer.
import { Listr } from "listr2";

const tasks = new Listr(
  [
    { title: "first", task: async () => {} },
    {
      title: "second",
      task: async (context, task) => {
        task.output = "working";
        context.value = 42;
      },
    },
  ],
  { renderer: "silent" },
);
const context = await tasks.run();
console.log(JSON.stringify(context), JSON.stringify(tasks.tasks.map((task) => task.state)));
