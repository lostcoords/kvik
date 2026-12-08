// env-paths: the paths of an app, under a home folder that the runner sets.
import envPaths from "env-paths";

const paths = envPaths("my-app", { suffix: "" });
console.log(Object.keys(paths).sort().join(","), paths.config.endsWith("my-app"), paths.data.includes("my-app"));
