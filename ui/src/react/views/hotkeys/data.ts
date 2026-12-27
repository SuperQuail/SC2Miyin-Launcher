import { fromSc2Combo } from "./format";
import gameUnits from "./gameUnits.json";

/** 基础游戏数据：由参考项目的游戏目录数据生成（单位 / 命令卡 / 默认键）。 */
export type Race = "terran" | "protoss" | "zerg" | "custom";
export type RaceTab = Race | "global" | "quickcast" | "parsed";
export type CommandKind = "train" | "build" | "ability" | "upgrade";

export interface HotkeyCommand {
  /** .SC2Hotkeys 里的键：`<ButtonId>/<UnitId>` 或共享命令 ID */
  id: string;
  name: string;
  hotkey: string;
  /** 命令卡上的格子，0-14（3 行 x 5 列） */
  slot: number;
  kind: CommandKind;
}

export interface HotkeyCard {
  name: string;
  commands: HotkeyCommand[];
}

export interface HotkeyUnit {
  id: string;
  name: string;
  role: string;
  race: Race;
  /** 一个单位可能有多张命令卡（基础卡、建造卡、升级卡）。 */
  cards?: HotkeyCard[];
  commands: HotkeyCommand[];
}

export interface GlobalCommand {
  id: string;
  name: string;
  hotkey: string;
}

export const RACES: Array<{ id: RaceTab; label: string }> = [
  { id: "terran", label: "泰伦" },
  { id: "protoss", label: "星灵" },
  { id: "zerg", label: "异虫" },
  { id: "global", label: "全局" },
  { id: "quickcast", label: "快捷施法" },
  { id: "parsed", label: "战役专有快捷键" },
];

/** 参考数据里只有英文单位名；这里按国服译名显示。 */
const UNIT_NAMES: Record<string, string> = {
  Armory: "军械库",
  Banshee: "女妖",
  Barracks: "兵营",
  Battlecruiser: "战列巡航舰",
  Bunker: "地堡",
  "Command Center": "指挥中心",
  Cyclone: "飓风",
  "Engineering Bay": "工程站",
  Factory: "重工厂",
  "Fusion Core": "聚变芯体",
  Ghost: "幽灵",
  "Ghost Academy": "幽灵军校",
  Hellbat: "恶蝠",
  Liberator: "解放者",
  Marauder: "掠夺者",
  Marine: "陆战队员",
  Medivac: "医疗运输机",
  "Missile Turret": "导弹塔",
  MULE: "矿骡",
  Raven: "渡鸦",
  Reaper: "死神",
  Refinery: "精炼厂",
  SCV: "工程车",
  "Sensor Tower": "感应塔",
  "Siege Tank": "攻城坦克",
  Starport: "星港",
  Stone: "岩石",
  "Supply Depot": "补给站",
  Thor: "雷神",
  Viking: "维京战机",
  "Widow Mine": "寡妇雷",
  Adept: "使徒",
  Assimilator: "吸收舱",
  Carrier: "航母",
  "Cybernetics Core": "控制核心",
  "Dark Shrine": "黑暗圣殿",
  "Dark Templar": "黑暗圣堂武士",
  Disruptor: "干扰者",
  "Fleet Beacon": "舰队航标",
  Forge: "锻造炉",
  Gateway: "传送门",
  "High Templar": "高阶圣堂武士",
  Mothership: "母舰",
  "Mothership Core": "母舰核心",
  Nexus: "星灵枢纽",
  Observer: "侦测器",
  Oracle: "先知",
  Phoenix: "凤凰",
  "Photon Cannon": "光子炮台",
  Probe: "探机",
  Pylon: "水晶塔",
  "Robotics Bay": "机械台",
  "Robotics Facility": "机械工厂",
  Sentry: "哨兵",
  "Shield Battery": "护盾电池",
  Stalker: "追猎者",
  Stargate: "星门",
  "Templar Archives": "圣堂档案馆",
  "Twilight Council": "暮光议会",
  "Void Ray": "虚空辉光舰",
  "Warp Prism": "折跃棱镜",
  Zealot: "狂热者",
  Baneling: "爆虫",
  "Baneling Nest": "爆虫巢",
  "Brood Lord": "巢虫领主",
  Corruptor: "腐化者",
  Drone: "工蜂",
  "Evolution Chamber": "进化腔",
  Extractor: "萃取房",
  Hatchery: "孵化场",
  Hydralisk: "刺蛇",
  "Hydralisk Den": "刺蛇巢",
  "Infestation Pit": "感染深渊",
  Infestor: "感染虫",
  Larva: "幼虫",
  Lurker: "潜伏者",
  "Lurker Den": "潜伏者巢",
  "Nydus Network": "坑道网络",
  Overlord: "王虫",
  Overseer: "眼虫",
  Queen: "女王",
  Ravager: "破坏者",
  Roach: "蟑螂",
  "Roach Warren": "蟑螂温室",
  "Spawning Pool": "分裂池",
  "Spine Crawler": "脊刺爬虫",
  Spire: "尖塔",
  "Spore Crawler": "孢子爬虫",
  "Swarm Host": "虫群宿主",
  Ultralisk: "雷兽",
  "Ultralisk Cavern": "雷兽窟",
  Viper: "飞蛇",
  Zergling: "跳虫",
};

export function translateUnitName(name: string): string {
  name = name.split("///", 1)[0].trim() || name;
  const spaced = name.replace(/([a-z])([A-Z])/g, "$1 $2");
  return UNIT_NAMES[name] ?? UNIT_NAMES[spaced] ?? name;
}

const CARD_NAMES: Record<string, string> = {
  Structure: "建筑",
  "Advanced Structure": "高级建筑",
  "Build Structure": "建造建筑",
  "Build Advanced Structure": "高级建筑",
  "Warp In Structure": "折跃建筑",
  "Warp In Advanced Structure": "折跃高级建筑",
  "Advanced Mutation": "高级变异",
  "Auto-Turret": "自动炮台",
  Basic: "基础命令",
  "Basic Mutation": "基础变异",
  Broodling: "巢虫",
  Burrowed: "潜地",
  Changeling: "拟态虫",
  Cocoon: "茧",
  "Creep Tumor": "菌毯肿瘤",
  Flying: "飞行",
  "Generating Creep": "菌毯",
  "Greater Spire": "大尖塔",
  Hallucinations: "幻象",
  Hive: "蜂巢",
  Lair: "巢穴",
  Locust: "蝗虫",
  Lowered: "降下",
  "Orbital Command": "轨道控制基地",
  "Planetary Fortress": "行星要塞",
  Raised: "升起",
  Shade: "阴影",
  "Tech Lab": "科技实验室",
  Unburrowed: "钻出",
  "Ventral Sacs": "腹囊",
  "Warp Gate": "折跃门",
  Abilities: "技能",
  Upgrades: "升级",
};

const COMMAND_NAMES: Record<string, string> = {
  Move: "移动",
  Stop: "停止",
  "Hold Position": "驻守",
  Patrol: "巡逻",
  Attack: "攻击",
  Gather: "采集",
  "Return Cargo": "返回资源",
  Repair: "修理",
  Spray: "喷漆",
  Halt: "停止",
  Cancel: "取消",
  Rally: "集结点",
  "Set Rally Point": "设置集结点",
  "Select Builder": "选择建造者",
  "Unload All": "全部卸载",
  "Load All": "全部装载",
  "Lift Off": "升空",
  Land: "降落",
  Burrow: "潜地",
  Unburrow: "钻出",
  Load: "装载",
  Unload: "卸载",
  "Siege Mode": "攻城模式",
  "Tank Mode": "坦克模式",
  "Assault Mode": "突击模式",
  "Fighter Mode": "战机模式",
  "Use Stimpack": "使用兴奋剂",
  "Build Structure": "建造建筑",
  "Build Advanced Structure": "高级建筑",
};

function commandName(name: string): string {
  for (const [prefix, label] of [
    ["Build ", "建造"],
    ["Train ", "训练"],
    ["Warp In ", "折跃"],
    ["Summon ", "召唤"],
    ["Research ", "研究"],
    ["Upgrade to ", "升级为"],
    ["Upgrade ", "升级"],
    ["Use ", "使用"],
  ]) {
    if (name.startsWith(prefix)) {
      const rest = name.slice(prefix.length);
      return label + (UNIT_NAMES[rest] ?? CARD_NAMES[rest] ?? rest);
    }
  }
  return COMMAND_NAMES[name] ?? name;
}

const display = (command: HotkeyCommand): HotkeyCommand => ({
  ...command,
  name: commandName(command.name),
  hotkey: fromSc2Combo(command.hotkey),
});

const REAL_UNITS: HotkeyUnit[] = (gameUnits as unknown as HotkeyUnit[]).map((unit) => {
  const name = UNIT_NAMES[unit.name] ?? unit.name;
  const cardName = (value: string) =>
    value === unit.name ? name : CARD_NAMES[value] ?? UNIT_NAMES[value] ?? value;
  return {
    ...unit,
    name,
    role: unit.role === "人族单位" ? "泰伦单位" : unit.role,
    commands: unit.commands.map(display),
    cards: unit.cards?.map((card) => ({
      ...card,
      name: cardName(card.name),
      commands: card.commands.map(display),
    })),
  };
});

export const UNITS: HotkeyUnit[] = REAL_UNITS;

export const GLOBAL_COMMANDS: GlobalCommand[] = [
  { id: "Global/IdleWorker", name: "空闲农民", hotkey: "F1" },
  { id: "Global/BaseCamera", name: "主基地视角", hotkey: "Backspace" },
  { id: "Global/MenuGame", name: "游戏菜单", hotkey: "F10" },
  { id: "Global/Chat", name: "聊天", hotkey: "Enter" },
  { id: "Global/ControlGroupAssign1", name: "编队 1", hotkey: "Ctrl+1" },
  { id: "Global/ControlGroupRecall1", name: "召回编队 1", hotkey: "1" },
  { id: "Global/ControlGroupAssign2", name: "编队 2", hotkey: "Ctrl+2" },
  { id: "Global/ControlGroupRecall2", name: "召回编队 2", hotkey: "2" },
  { id: "Global/ScoreScreen", name: "计分板", hotkey: "Tab" },
  { id: "Global/Pause", name: "暂停", hotkey: "Pause" },
];


