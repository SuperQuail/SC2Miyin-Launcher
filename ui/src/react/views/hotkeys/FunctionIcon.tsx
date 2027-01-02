/** 全局命令没有单位贴图，按操作显示图标。编队、位置和英雄的编号沿用游戏名称。 */
const paths = {
  group: "M9 4a3 3 0 1 0 0 6 3 3 0 1 0 0-6M3 19v-2a6 5 0 0 1 12 0v2H3M15 4a3 3 0 0 1 0 6m2 3q4 1 4 6h-3",
  camera: "M3 7V4h4m10 0h4v3m0 10v3h-4M7 20H3v-3M12 7a5 5 0 1 0 0 10 5 5 0 1 0 0-10M12 4v3m0 10v3M4 12h3m10 0h3",
  hero: "M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1Z",
  unit: "M5 11V8l3-4h8l3 4v3l2 2v4l-6 4H9l-6-4v-4l2-2M7 10h10l-2 5H9ZM9 18v2m6-2v2",
  ability: "M14 2 4 14h7l-1 8 10-13h-7Z",
  chat: "M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-8l-6 4v-4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM7 9h10M7 13h7",
  map: "M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2ZM9 4v14m6 2V6",
  audio: "M3 9h4l5-5v16l-5-5H3ZM16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14",
  pause: "M7 5h3v14H7ZM14 5h3v14h-3Z",
  menu: "M4 6h16M4 12h16M4 18h16",
  play: "M5 4v16l14-8ZM20 4v16",
  keyboard: "M2 5h20v14H2ZM6 9h.4M10 9h.4M14 9h.4M18 9h.4M6 12h.4M10 12h.4M14 12h.4M18 12h.4M8 15h8",
};

function symbol(id: string): keyof typeof paths {
  if (/ControlGroup|Subgroup/.test(id)) return "group";
  if (/Camera|Screen/.test(id)) return "camera";
  if (/HeroSelect/.test(id)) return "hero";
  if (/Unit|Worker|Army|Selection|WarpIn/.test(id)) return "unit";
  if (/Ability|Target/.test(id)) return "ability";
  if (/Chat|Social|Message/.test(id)) return "chat";
  if (/Minimap|Ping|Alert/.test(id)) return "map";
  if (/PTT|Sound|Music/.test(id)) return "audio";
  if (/Pause/.test(id)) return "pause";
  if (/Menu/.test(id)) return "menu";
  if (/Replay|Observe|Leader/.test(id)) return "play";
  return "keyboard";
}

export function FunctionIcon({ id }: { id: string }) {
  const number = /ControlGroup\w+(\d)$/.exec(id)?.[1];
  return <svg aria-hidden="true" className="hk-function" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round">
    <path d={paths[symbol(id)]} transform={number ? "translate(0,3) scale(.76)" : undefined} />
    {number && <text x="18" y="11" fontSize="10" fill="currentColor" fontWeight="bold" stroke="none"
      textAnchor="middle">{number}</text>}
  </svg>;
}

export function globalGroup(id: string) {
  switch (symbol(id)) {
    case "unit": case "hero": case "ability": return "部队与英雄";
    case "group": return "编队";
    case "camera": case "map": return "镜头与地图";
    case "chat": case "audio": case "menu": return "菜单与交流";
    case "play": return "回放与观战";
    default: return "其他全局键";
  }
}
