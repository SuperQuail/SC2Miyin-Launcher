export const ART = "/sc2-art/";

/** 只给语义明确的通用命令配参考项目图标。 */
export function iconForText(text: string): string | null {
  const value = text.toLowerCase();
  if (value.includes("cancel")) return ART + "btn-command-cancel.png";
  if (value.includes("hold")) return ART + "btn-command-holdposition.png";
  if (value.includes("patrol")) return ART + "btn-command-patrol.png";
  if (value.includes("stop")) return ART + "btn-command-stop.png";
  if (value.includes("attack")) return ART + "btn-command-attack.png";
  if (value.includes("upgrade") || value.includes("learn") || value.includes("research") || value.includes("movementspeed")) {
    return ART + "btn-command-terran-buildadvancedstructure.png";
  }
  if (value.includes("build")) return ART + "btn-command-terran-buildstructure.png";
  if (value.includes("move") && !value.includes("remove")) return ART + "btn-command-move.png";
  return null;
}
