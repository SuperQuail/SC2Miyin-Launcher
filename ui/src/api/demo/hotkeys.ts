import type { CampaignUnit, HotkeyEntry, HotkeyProfileInfo, CampaignHotkeyEntry } from "../types";
import { delay } from "./fixtures";

const profiles: HotkeyProfileInfo[] = [
  {
    account: "演示账号",
    name: "弥音演示.SC2Hotkeys",
    path: "demo/Accounts/1001/Hotkeys/弥音演示.SC2Hotkeys",
    modified: 1762000000,
    size: 222,
  },
];

let previous: HotkeyEntry[] | undefined;
let entries: HotkeyEntry[] = [
  { section: "hotkeys", id: "TargetChoose", value: "LeftMouseButton,E" },
  { section: "hotkeys", id: "HeroSelect0", value: "F3,BackMouseButton" },
  { section: "commands", id: "MiyinHero/BlinkStrike", value: "Q" },
  { section: "commands", id: "GaryStetmannOrb/GaryStetmann", value: "Q" },
];

let campaignUnits: CampaignUnit[] = [
  {
    id: "GaryStetmann",
    name: "盖瑞",
    group: "XMStetmann",
    commands: [
      { button: "GaryStetmannOrb", name: "E-Gorb", key: "T", slot: 10 },
      { button: "SuperGaryStetmann", name: "超级盖瑞", key: "B", slot: 6 },
      { button: "GaryStetmannRecall", name: "半稳定物质传送", key: "R", slot: 12 },
      { button: "MorphToSuperGaryStetmann", name: "超级盖瑞变形程序", key: "U", slot: 13 },
    ],
  },
  {
    id: "AlarakCoop",
    name: "阿拉纳克",
    group: "XMAlarak",
    commands: [
      { button: "DeadlyChargeAlarak", name: "致命冲锋", key: "Q", slot: 10 },
      { button: "KnockbackAlarak", name: "击退", key: "E", slot: 12 },
      { button: "AlarakEmpower", name: "强化", key: "R", slot: 13 },
    ],
  },
];

let campaignEntries: CampaignHotkeyEntry[] = [
  { file: "Mods/XM/XMStetmann.SC2Mod/zhCN.SC2Data/LocalizedData/gamehotkeys.txt", button: "GaryStetmannOrb", key: "T" },
  { file: "Mods/XM/XMStetmann.SC2Mod/zhCN.SC2Data/LocalizedData/gamehotkeys.txt", button: "SuperGaryStetmann", key: "B" },
  { file: "Mods/XM/XMCore.SC2Mod/zhCN.SC2Data/LocalizedData/GameHotkeys.txt", button: "CommanderAbility0", key: "Z" },
];

export const hotkeysDemo = {
  hotkeyDefaults: async () => [],
  hotkeyIcons: async (items: unknown[]) => items.map(() => null),
  releaseHotkeyAssets: async () => {},
  listHotkeyProfiles: async (): Promise<HotkeyProfileInfo[]> => {
    await delay(120);
    return profiles;
  },
  readHotkeyProfile: async (path: string): Promise<HotkeyEntry[]> => {
    await delay(120);
    if (!profiles.some((profile) => profile.path === path)) {
      throw new Error("热键档不存在");
    }
    return entries.map((entry) => ({ ...entry }));
  },
  updateHotkeyProfile: async (path: string, changes: HotkeyEntry[], expected: HotkeyEntry[]): Promise<HotkeyEntry[]> => {
    await delay(160);
    if (!profiles.some((profile) => profile.path === path)) {
      throw new Error("热键档不存在");
    }
    if (JSON.stringify(entries) !== JSON.stringify(expected)) {
      throw new Error("热键档内容已变化，未写入。请刷新后重新编辑。");
    }
    previous = entries;
    entries = entries.map((entry) => {
      const change = changes.find(
        (item) => item.section === entry.section && item.id === entry.id,
      );
      return change ? { ...entry, value: change.value } : entry;
    });
    for (const change of changes) {
      if (!entries.some((entry) => entry.section === change.section && entry.id === change.id)) {
        entries.push({ ...change });
      }
    }
    return entries.map((entry) => ({ ...entry }));
  },
  listCampaignHotkeys: async (): Promise<CampaignHotkeyEntry[]> => {
    await delay(150);
    return campaignEntries.map((entry) => ({ ...entry }));
  },
  restoreHotkeyProfile: async (path: string, expected: HotkeyEntry[]): Promise<HotkeyEntry[]> => {
    if (!previous || profiles[0].path !== path || JSON.stringify(entries) !== JSON.stringify(expected)) {
      throw new Error("此热键档没有可恢复的备份，或档案已变化");
    }
    [entries, previous] = [previous, entries];
    return entries.map((entry) => ({ ...entry }));
  },
  listCampaignUnits: async (_slot: string, _id: string, mode?: "preload" | "refresh"): Promise<CampaignUnit[]> => {
    if (mode === "preload") return [];
    await delay(180);
    return campaignUnits.map((unit) => ({
      ...unit,
      commands: unit.commands.map((command) => ({ ...command })),
    }));
  },
  updateCampaignHotkeys: async (
    _slot: string,
    _variantId: string,
    changes: CampaignHotkeyEntry[],
  ): Promise<CampaignHotkeyEntry[]> => {
    await delay(180);
    campaignEntries = campaignEntries.map((entry) => {
      const change = changes.find((item) => item.button === entry.button);
      return change ? { ...entry, key: change.key } : entry;
    });
    campaignUnits = campaignUnits.map((unit) => ({
      ...unit,
      commands: unit.commands.map((command) => {
        const change = changes.find((item) => item.button === command.button);
        return change ? { ...command, key: change.key } : command;
      }),
    }));
    return campaignEntries.map((entry) => ({ ...entry }));
  },
};
