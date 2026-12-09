import { copyFile } from "node:fs/promises";

for (const file of ["index.html", "style.css"]) {
  await copyFile(new URL("../ui/" + file, import.meta.url), new URL("../ui/dist/" + file, import.meta.url));
}
