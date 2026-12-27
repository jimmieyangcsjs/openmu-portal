use chrono::{DateTime, FixedOffset, Utc};
use std::collections::HashMap;

use crate::i18n_data;

pub fn beijing_offset() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("valid UTC+8 offset")
}

pub fn format_utc_to_beijing(raw: &str) -> String {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return dt
            .with_timezone(&beijing_offset())
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
        return naive
            .and_utc()
            .with_timezone(&beijing_offset())
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
    }
    raw.to_string()
}

pub fn format_countdown(next_start_utc: &str) -> String {
    let Ok(dt) = DateTime::parse_from_rfc3339(next_start_utc) else {
        return "-".to_string();
    };
    let secs = (dt.with_timezone(&Utc) - Utc::now()).num_seconds();
    if secs <= 0 {
        return "即将开始".to_string();
    }
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}天 {hours}小时 {mins}分钟")
    } else if hours > 0 {
        format!("{hours}小时 {mins}分钟")
    } else {
        format!("{mins}分钟")
    }
}

pub fn format_number(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn coin_type_label(coin_type: &str) -> &'static str {
    match coin_type {
        "GoblinPoints" => "小霸王币",
        "WCoinC" => "WCoin (C)（历史）",
        "WCoinP" => "WCoin (P)（历史）",
        _ => "未知币种",
    }
}

pub fn coin_type_short(coin_type: &str) -> &'static str {
    match coin_type {
        "GoblinPoints" => "小霸王币",
        "WCoinC" => "WCoinC(旧)",
        "WCoinP" => "WCoinP(旧)",
        _ => "未知",
    }
}

pub fn account_state_label(state: &str) -> &'static str {
    match state {
        "Normal" => "正常",
        "Spectator" => "观战",
        "GameMaster" => "管理员",
        "GameMasterInvisible" => "隐身管理员",
        "Banned" => "已封禁",
        "TemporarilyBanned" => "临时封禁",
        _ => "正常",
    }
}

pub fn account_state_code_label(state: i32) -> &'static str {
    match state {
        0 => "正常",
        1 => "观战",
        2 => "管理员 (GM)",
        3 => "隐身管理员",
        4 => "永久封禁",
        5 => "临时封禁",
        _ => "未知",
    }
}

pub fn character_status_label(status: i32) -> &'static str {
    match status {
        0 => "正常",
        1 => "已封禁",
        32 => "管理员 (GM)",
        _ => "未知",
    }
}

pub fn hero_state_label(state: i32) -> &'static str {
    match state {
        0 => "新手",
        1 => "英雄",
        2 => "微光英雄",
        3 => "正常",
        4 => "红名警告",
        5 => "一阶红名",
        6 => "二阶恶人",
        _ => "正常",
    }
}

pub fn guild_position_label(pos: i16) -> &'static str {
    match pos {
        1 => "成员",
        2 => "战盟盟主",
        3 => "战斗队长",
        4 => "副盟主",
        _ => "无",
    }
}

/// 解析 OpenMU `LocalizedString` 多语言编码格式，例如：
/// `Dark Knight||de=Dunkler Ritter||zh-CN=剑士||@src=CharacterClassNames/DarkKnight||@stamp=5594df9b`
/// 返回 `(基础英文名, 优先简体中文译文)`；若不含 `||` 则直接返回 `(raw.trim(), None)`。
pub fn parse_localized_string(raw: &str) -> (&str, Option<&str>) {
    let trimmed = raw.trim();
    if !trimmed.contains("||") {
        return (trimmed, None);
    }
    let mut parts = trimmed.split("||");
    let base = parts.next().unwrap_or(trimmed).trim();
    let mut zh_cn: Option<&str> = None;
    let mut zh_any: Option<&str> = None;
    for part in parts {
        let p = part.trim();
        if p.is_empty() || p.starts_with('@') {
            continue;
        }
        if let Some((lang, val)) = p.split_once('=') {
            let val = val.trim();
            if val.is_empty() {
                continue;
            }
            let lang_lower = lang.trim().to_ascii_lowercase();
            if matches!(lang_lower.as_str(), "zh-cn" | "zh_cn" | "zh-hans" | "zh_hans") {
                zh_cn = Some(val);
            } else if zh_any.is_none()
                && (lang_lower == "zh" || lang_lower.starts_with("zh-") || lang_lower.starts_with("zh_"))
            {
                zh_any = Some(val);
            }
        }
    }
    (base, zh_cn.or(zh_any))
}

pub fn class_name_zh(name: &str) -> String {
    let (base, embedded_zh) = parse_localized_string(name);
    let mapped = match base {
        "Dark Wizard" => "魔法师",
        "Soul Master" => "魔导师",
        "Grand Master" => "神导师",
        "Dark Knight" => "剑士",
        "Blade Knight" => "骑士",
        "Blade Master" => "神骑士",
        "Fairy Elf" => "弓箭手",
        "Muse Elf" => "圣射手",
        "High Elf" => "神射手",
        "Magic Gladiator" => "魔剑士",
        "Duel Master" => "剑圣",
        "Dark Lord" => "圣导师",
        "Lord Emperor" => "祭祀",
        "Summoner" => "召唤术师",
        "Bloody Summoner" => "唤魔师",
        "Dimension Master" => "召唤巫师",
        "Rage Fighter" => "格斗家",
        "Fist Master" => "格斗大师",
        _ => return embedded_zh.unwrap_or(base).to_string(),
    };
    mapped.to_string()
}

pub fn class_filter_options() -> &'static [(u8, &'static str)] {
    &[
        (0, "魔法师系"),
        (4, "剑士系"),
        (8, "弓箭手系"),
        (12, "魔剑士系"),
        (16, "圣导师系"),
        (20, "召唤术师系"),
        (24, "格斗家系"),
    ]
}

pub fn map_name_zh(map_name: Option<&str>) -> String {
    map_name_zh_with(map_name, &HashMap::new())
}

pub fn map_name_zh_with(map_name: Option<&str>, overrides: &HashMap<(String, String), String>) -> String {
    let Some(name) = map_name else {
        return "未知地图".to_string();
    };
    let (base, embedded_zh) = parse_localized_string(name);
    if let Some(ov) = overrides
        .get(&("map".to_string(), name.to_string()))
        .or_else(|| overrides.get(&("map".to_string(), base.to_string())))
    {
        return ov.clone();
    }
    let mapped = match base {
        "Lorencia" => "勇者大陆",
        "Dungeon" => "地下城",
        "Devias" => "冰风谷",
        "Noria" => "仙踪林",
        "Lost Tower" => "失落之塔",
        "Exile" => "流放之地",
        "Arena" => "古战场",
        "Atlans" => "亚特兰蒂斯",
        "Tarkan" => "死亡沙漠",
        "Icarus" => "天空之城",
        "Elbeland" => "幻术园",
        "Aida" => "幽暗森林",
        "Crywolf Fortress" => "狼魂要塞",
        "Kanturu" => "坎特鲁",
        "Kanturu Ruins" => "坎特鲁废墟",
        "Kanturu Remain" => "坎特鲁遗址",
        "Kanturu Relics" => "坎特鲁遗迹",
        "Refuge" | "Balgass Refuge" => "巴尔卡斯避难所",
        "Barracks" | "Balgass Barracks" => "巴尔卡斯兵营",
        "Swamp of Calmness" => "安宁池",
        "LaCleon" | "Raklion" => "冰霜之城",
        "Raklion Boss" | "Hatchery" => "冰霜巨蛛巢穴",
        "Santa's Village" | "Santa Village" => "圣诞村",
        "Vulcanus" => "火山",
        "Loren Market" => "罗兰市场",
        "Karutan 1" => "卡伦特 1",
        "Karutan 2" => "卡伦特 2",
        "Valley of Loren" => "罗兰峡谷",
        "Land of Trials" => "魔炼之地",
        "Kalima 1" => "卡利玛神庙 1",
        "Kalima 2" => "卡利玛神庙 2",
        "Kalima 3" => "卡利玛神庙 3",
        "Kalima 4" => "卡利玛神庙 4",
        "Kalima 5" => "卡利玛神庙 5",
        "Kalima 6" => "卡利玛神庙 6",
        "Kalima 7" => "失落的卡利玛 7",
        "Duel Arena" => "决斗竞技场",
        s if s.starts_with("Blood Castle") => return s.replace("Blood Castle", "血色城堡"),
        s if s.starts_with("Devil Square") => return s.replace("Devil Square", "恶魔广场"),
        s if s.starts_with("Chaos Castle") => return s.replace("Chaos Castle", "赤色要塞"),
        s if s.starts_with("Illusion Temple") => return s.replace("Illusion Temple", "幻影寺院"),
        s if s.starts_with("Doppelganger") || s.starts_with("Double Goer") => {
            return s
                .replace("Doppelganger", "生魂广场")
                .replace("Double Goer", "生魂广场")
        }
        s if s.starts_with("Imperial Guardian") => return s.replace("Imperial Guardian", "帝国要塞"),
        _ => return embedded_zh.unwrap_or(base).to_string(),
    };
    mapped.to_string()
}

pub fn mini_game_label(kind: &str) -> String {
    match kind {
        "BloodCastle" => "血色城堡".to_string(),
        "DevilSquare" => "恶魔广场".to_string(),
        "ChaosCastle" => "赤色要塞".to_string(),
        "IllusionTemple" => "幻影寺院".to_string(),
        "DoubleGoer" | "DoppelGanger" | "Doppelganger" => "生魂广场".to_string(),
        "ImperialGuardian" => "帝国要塞".to_string(),
        other => other.to_string(),
    }
}

#[allow(dead_code)]
pub fn event_name_zh(name: &str) -> String {
    event_name_zh_with(name, &HashMap::new())
}

pub fn event_name_zh_with(name: &str, overrides: &HashMap<(String, String), String>) -> String {
    let (base, embedded_zh) = parse_localized_string(name);
    if let Some(ov) = overrides
        .get(&("event".to_string(), name.to_string()))
        .or_else(|| overrides.get(&("event".to_string(), base.to_string())))
    {
        return ov.clone();
    }
    if let Some(zh) = i18n_data::lookup_event_zh(base) {
        return zh.to_string();
    }
    embedded_zh.unwrap_or(base).to_string()
}

pub fn server_name_zh(name: &str) -> String {
    let trimmed = name.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("gameserver") {
        let num_str = rest.trim().trim_start_matches('#').trim();
        if let Ok(idx) = num_str.parse::<i32>() {
            return format!("游戏 {} 线", idx + 1);
        }
    }
    if let Some(rest) = lower.strip_prefix("game server") {
        let num_str = rest.trim().trim_start_matches('#').trim();
        if let Ok(idx) = num_str.parse::<i32>() {
            return format!("游戏 {} 线", idx + 1);
        }
    }
    trimmed.to_string()
}

pub fn item_group_zh(group: i16) -> &'static str {
    i18n_data::item_group_label(group)
}

pub fn item_name_zh(
    group: Option<i16>,
    number: Option<i16>,
    raw_name: &str,
    overrides: &HashMap<(String, String), String>,
) -> String {
    let (base, embedded_zh) = parse_localized_string(raw_name);
    if let (Some(g), Some(n)) = (group, number) {
        let key = format!("{g}:{n}");
        if let Some(ov) = overrides.get(&("item".to_string(), key)) {
            return ov.clone();
        }
        if let Some(zh) = i18n_data::lookup_item_by_id(g, n) {
            return zh.to_string();
        }
    }
    if let Some(ov) = overrides
        .get(&("item".to_string(), raw_name.to_string()))
        .or_else(|| overrides.get(&("item".to_string(), base.to_string())))
    {
        return ov.clone();
    }
    if let Some(zh) = i18n_data::lookup_item_by_name(base) {
        return zh.to_string();
    }
    embedded_zh.unwrap_or(base).to_string()
}

pub fn ancient_set_zh(name: &str, overrides: &HashMap<(String, String), String>) -> String {
    let (base, embedded_zh) = parse_localized_string(name);
    if let Some(ov) = overrides
        .get(&("ancient_set".to_string(), name.to_string()))
        .or_else(|| overrides.get(&("ancient_set".to_string(), base.to_string())))
        .or_else(|| overrides.get(&("ancient".to_string(), name.to_string())))
        .or_else(|| overrides.get(&("ancient".to_string(), base.to_string())))
    {
        return ov.clone();
    }
    if let Some(zh) = i18n_data::lookup_ancient_set(base) {
        return zh.to_string();
    }
    embedded_zh.unwrap_or(base).to_string()
}

pub fn attribute_name_zh(name: &str) -> String {
    let (base, embedded_zh) = parse_localized_string(name);
    if let Some(zh) = i18n_data::lookup_attribute_zh(base) {
        return zh.to_string();
    }
    embedded_zh.unwrap_or(base).to_string()
}

pub fn slot_label(slot: i32) -> &'static str {
    match slot {
        0 => "主手武器",
        1 => "副手 / 盾牌",
        2 => "头盔",
        3 => "铠甲",
        4 => "护腿",
        5 => "护手",
        6 => "靴子",
        7 => "翅膀",
        8 => "宠物 / 守护",
        9 => "项链",
        10 => "左戒指",
        11 => "右戒指",
        _ => "装备",
    }
}

pub fn redeem_status_label(status: &str) -> &'static str {
    match status {
        "succeeded" => "发放成功",
        "pending" => "处理中",
        "uncertain" => "待核对（网络超时）",
        "failed" => "发放失败（已回滚）",
        _ => "未知",
    }
}

pub fn option_type_zh(t: &str) -> String {
    option_type_zh_with(t, &HashMap::new())
}

pub fn option_type_zh_with(t: &str, overrides: &HashMap<(String, String), String>) -> String {
    let (base, embedded_zh) = parse_localized_string(t);
    if let Some(ov) = overrides
        .get(&("option".to_string(), t.to_string()))
        .or_else(|| overrides.get(&("option".to_string(), base.to_string())))
    {
        return ov.clone();
    }
    match base {
        "Option" => "追加属性".to_string(),
        "Excellent Option" => "卓越属性".to_string(),
        "Ancient Option" | "Ancient Bonus" | "Ancient Bonus Option" => "套装属性".to_string(),
        "Wing Option" => "翅膀属性".to_string(),
        "Socket Option" => "荧光镶嵌".to_string(),
        "Socket Bonus Option" => "荧光套装奖励".to_string(),
        "Socket Seed Sphere" => "莹之石属性".to_string(),
        "Harmony Option" | "Jewel of Harmony Option" => "再生强化".to_string(),
        "Guardian Option" => "380级强化".to_string(),
        "Luck (Critical Damage Chance 5%)" => "幸运（幸运一击概率 +5%）".to_string(),
        "Blue Fenrir Option" => "蓝炎狼兽属性（防御增强）".to_string(),
        "Black Fenrir Option" => "黑炎狼兽属性（攻击增强）".to_string(),
        "Gold Fenrir Option" => "金炎狼兽属性（全能增强）".to_string(),
        "Dark Horse Option" => "黑王马属性".to_string(),
        other => embedded_zh.unwrap_or(other).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn event_names_match_openmu_plugin_resources() {
        let cases = [
            ("BloodCastleStartPlugIn", "血色城堡"),
            ("DevilSquareStartPlugIn", "恶魔广场"),
            ("ChaosCastleStartPlugIn", "赤色要塞"),
            ("IllusionTempleStartPlugIn", "幻影寺院"),
            ("KanturuStartPlugIn", "坎特鲁噩梦塔"),
            ("Golden Invasion", "黄金部队入侵"),
            ("Red Dragon Invasion", "火龙王入侵"),
            ("White Wizard Invasion", "白巫师入侵"),
            ("Happy Hour", "双倍经验欢乐时光"),
            ("Wandering Merchants", "流浪商人来访"),
            ("Moss Merchant", "莫斯神秘商人"),
            ("Raklion Event", "冰霜巨蛛事件"),
            ("Crywolf Event", "狼魂要塞攻防战"),
            ("Castle Siege", "罗兰攻城战"),
            ("Doppelganger event", "生魂广场"),
            ("Imperial Guardian event", "帝国要塞"),
            ("Skeleton King Invasion", "骷髅王入侵"),
            ("Loren Deep Event", "罗兰峡谷深处事件"),
            ("Medusa", "美杜莎入侵"),
        ];
        for (raw, expected) in cases {
            assert_eq!(event_name_zh(raw), expected, "event mismatch for {raw}");
        }
        assert_eq!(server_name_zh("GameServer 0"), "游戏 1 线");
        assert_eq!(server_name_zh("GameServer 1"), "游戏 2 线");
    }

    #[test]
    fn item_and_option_translations_and_override_precedence() {
        let empty = HashMap::new();
        assert_eq!(item_group_zh(0), "剑类武器");
        assert_eq!(item_group_zh(14), "宝石/药水/宝箱");
        assert_eq!(item_name_zh(Some(14), Some(13), "Jewel of Bless", &empty), "祝福宝石");
        assert_eq!(item_name_zh(Some(14), Some(14), "Jewel of Soul", &empty), "灵魂宝石");
        assert_eq!(item_name_zh(Some(12), Some(15), "Jewel of Chaos", &empty), "玛雅之石");
        assert_eq!(item_name_zh(Some(12), Some(36), "Wing of Storm", &empty), "暴风之翼");
        assert_eq!(option_type_zh("Jewel of Harmony Option"), "再生强化");
        assert_eq!(option_type_zh("Socket Bonus Option"), "荧光套装奖励");
        assert_eq!(coin_type_label("GoblinPoints"), "小霸王币");
        assert_eq!(coin_type_short("GoblinPoints"), "小霸王币");
        assert_eq!(attribute_name_zh("Maximum Health"), "最大生命值");
        assert_eq!(attribute_name_zh("Excellent Damage Chance"), "卓越一击概率");
        assert_eq!(ancient_set_zh("Hyon", &empty), "汉斯的龙王");

        let mut overrides = HashMap::new();
        overrides.insert(("item".to_string(), "14:13".to_string()), "至尊祝福宝石".to_string());
        overrides.insert(("event".to_string(), "BloodCastleStartPlugIn".to_string()), "血色城堡（活动版）".to_string());
        assert_eq!(item_name_zh(Some(14), Some(13), "Jewel of Bless", &overrides), "至尊祝福宝石");
        assert_eq!(event_name_zh_with("BloodCastleStartPlugIn", &overrides), "血色城堡（活动版）");
    }

    #[test]
    fn strips_openmu_localized_string_pipe_metadata() {
        let empty = HashMap::new();
        assert_eq!(
            class_name_zh("Dark Knight||de=Dunkler Ritter||zh-CN=剑士||@src=CharacterClassNames/DarkKnight||@stamp=5594df9b"),
            "剑士"
        );
        assert_eq!(
            map_name_zh(Some("Lorencia||zh-CN=勇者大陆||@src=MapNames/Lorencia||@stamp=47cb3df4")),
            "勇者大陆"
        );
        assert_eq!(
            map_name_zh(Some("CustomMap||de=Test||zh-CN=自定义秘境||@src=MapNames/Custom||@stamp=1234")),
            "自定义秘境"
        );
        assert_eq!(
            item_name_zh(
                None,
                None,
                "Mystery Orb||zh-CN=神秘宝珠||@src=ItemNames/MysteryOrb||@stamp=abcd",
                &empty
            ),
            "神秘宝珠"
        );
        assert_eq!(
            event_name_zh("Golden Invasion||zh-CN=黄金部队||@src=Events/Golden||@stamp=1111"),
            "黄金部队入侵"
        );
    }
}
