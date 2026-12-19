import type { ComposedFile, Composition } from "../../../../api/types";

function layerName({ layer }: ComposedFile) {
  return layer.kind === "campaign" ? "Mod 本体" : layer.name + "（优先级 " + layer.priority + "）";
}

/** 直接采用后端合成结果，避免对覆盖规则和同优先级顺序作二次推断。 */
export function PatchConflicts({ composition }: { composition: Composition }) {
  if (!composition.overridden.length) return null;
  const winners = new Map(composition.files.map((file) => [file.target.toLowerCase(), file]));
  return (
    <details className="patch-panel__note patch-panel__conflicts">
      <summary>同路径覆盖 · {composition.overridden.length} 项</summary>
      {composition.overridden.map((file, index) => {
        const winner = winners.get(file.target.toLowerCase());
        return winner && (
          <p key={index}>{file.target} · {layerName(winner)} 覆盖 {layerName(file)}</p>
        );
      })}
    </details>
  );
}
