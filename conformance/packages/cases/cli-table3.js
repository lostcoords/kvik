// cli-table3: render a table.
import Table from "cli-table3";

const table = new Table({ head: ["Name", "Size"], colWidths: [10, 8] });
table.push(["a.txt", 12], ["long name here", 3]);
console.log(table.toString());
const compact = new Table({ chars: { mid: "", "left-mid": "", "mid-mid": "", "right-mid": "" } });
compact.push({ key: "value" });
console.log(compact.toString());
