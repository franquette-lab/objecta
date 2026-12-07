import { ObjectaItem } from "../types/objecta";

export function evaluateFormula(
  formulaRaw: string,
  items: ObjectaItem[],
  propertiesMap: Record<string, Record<string, string>>
): string {
  const expr = formulaRaw.trim();
  if (!expr.startsWith("=")) return expr;

  const clean = expr.slice(1).trim();

  // 1. =NOW() -> Date et heure actuelles formatées
  if (/^NOW\(\)$/i.test(clean)) {
    return new Date().toLocaleString("fr-FR", {
      dateStyle: "short",
      timeStyle: "short",
    });
  }

  // 2. =COUNT(...) -> Compte les objets (tout, par type ou par filtre clé:"valeur")
  const countMatch = clean.match(/^COUNT\((.*)\)$/i);
  if (countMatch) {
    const arg = countMatch[1].trim();
    if (!arg) {
      // Exclut les objets formules eux-mêmes du comptage global
      return String(items.filter((i) => i.object_type !== "formula").length);
    }

    // Filtre clé:"valeur" (ex: tags:"Urgent", project:"Objecta", type:"image")
    const filterMatch = arg.match(/^([a-zA-Z0-9_]+)\s*:\s*["']?([^"']+)["']?$/);
    if (filterMatch) {
      const key = filterMatch[1].toLowerCase();
      const targetVal = filterMatch[2].toLowerCase();

      const matching = items.filter((item) => {
        if (item.object_type === "formula") return false;
        if (key === "type") return item.object_type.toLowerCase() === targetVal;

        const propVal = (propertiesMap[item.id]?.[key] || "").toLowerCase();
        // Si ce sont des tags séparés par des virgules, vérifie chaque tag
        if (key === "tags") {
          return propVal
            .split(",")
            .map((t) => t.trim())
            .includes(targetVal);
        }
        return propVal.includes(targetVal);
      });

      return String(matching.length);
    }
    return "Erreur syntaxe COUNT";
  }

  // 3. =SUM(champ) ou =AVG(champ) -> Somme ou moyenne d'une propriété (ex: prix) ou dans le texte
  const mathMatch = clean.match(/^(SUM|AVG)\(([a-zA-Z0-9_]+)\)$/i);
  if (mathMatch) {
    const fn = mathMatch[1].toUpperCase();
    const field = mathMatch[2].toLowerCase();
    const values: number[] = [];

    for (const item of items) {
      if (item.object_type === "formula") continue;

      // Cherche d'abord dans les propriétés de l'objet (ex: prix: 120)
      const propRaw = propertiesMap[item.id]?.[field];
      if (propRaw !== undefined && propRaw.trim() !== "") {
        const num = parseFloat(propRaw.replace(",", ".").replace(/[^0-9.-]/g, ""));
        if (!isNaN(num)) {
          values.push(num);
          continue;
        }
      }

      // Sinon cherche dans le texte du bloc (ex: "prix: 150" ou "prix = 150")
      if (item.object_type === "text") {
        const regex = new RegExp(`${field}\\s*[:=]\\s*([0-9]+(?:[.,][0-9]+)?)`, "i");
        const found = item.content.match(regex);
        if (found) {
          values.push(parseFloat(found[1].replace(",", ".")));
        }
      }
    }

    if (values.length === 0) return "0";
    const sum = values.reduce((a, b) => a + b, 0);
    const result = fn === "AVG" ? sum / values.length : sum;
    return Number.isInteger(result) ? String(result) : result.toFixed(2);
  }

  return "Formule inconnue";
}
