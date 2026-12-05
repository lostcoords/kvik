// kleur: styles with colors enabled.
import kleur from "kleur";

kleur.enabled = true;
console.log(
  JSON.stringify(kleur.red("red")),
  JSON.stringify(kleur.bold().underline("both")),
  JSON.stringify(kleur.green().bgBlack("nested")),
);
