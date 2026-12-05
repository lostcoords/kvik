// adm-zip: build a zip in memory, read it back, and extract.
import fs from "node:fs";
import AdmZip from "adm-zip";

const zip = new AdmZip();
zip.addFile("a.txt", Buffer.from("alpha"));
zip.addFile("dir/b.txt", Buffer.from("beta"));
const data = zip.toBuffer();
const read = new AdmZip(data);
console.log(
  JSON.stringify(
    read
      .getEntries()
      .map((entry) => entry.entryName)
      .sort(),
  ),
  read.readAsText("dir/b.txt"),
);
read.extractAllTo("unzipped", true);
console.log(fs.readFileSync("unzipped/a.txt", "utf8"));
