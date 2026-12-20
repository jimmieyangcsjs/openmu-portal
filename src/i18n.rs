use chrono::{DateTime, FixedOffset, Utc};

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
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn coin_type_label(coin_type: &str) -> &'static str {
    match coin_type {
        "WCoinC" => "WCoin (C) 积分",
        "WCoinP" => "WCoin (P) 绑定币",
        "GoblinPoints" => "哥布林积分",
        _ => "未知币种",
    }
}

pub fn coin_type_short(coin_type: &str) -> &'static str {
    match coin_type {
        "WCoinC" => "WCoinC",
        "WCoinP" => "WCoinP",
        "GoblinPoints" => "GoblinPoints",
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

pub fn class_name_zh(name: &str) -> String {
    let mapped = match name {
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
        _ => return name.to_string(),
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
    let Some(name) = map_name else {
        return "未知地图".to_string();
    };
    let mapped = match name {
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
        "Refuge" => "巴尔卡斯避难所",
        "Barracks" => "巴尔卡斯兵营",
        "Swamp of Calmness" => "安宁池",
        "LaCleon" | "Raklion" => "冰霜之城",
        "Raklion Boss" => "冰霜巨蛛巢穴",
        "Santa's Village" => "圣诞村",
        "Vulcanus" => "火山",
        "Loren Market" => "罗兰市场",
        "Karutan 1" => "卡伦特 1",
        "Karutan 2" => "卡伦特 2",
        "Valley of Loren" => "罗兰峡谷",
        "Land of Trials" => "魔炼之地",
        _ => return name.to_string(),
    };
    mapped.to_string()
}

pub fn mini_game_label(kind: &str) -> String {
    match kind {
        "BloodCastle" => "血色城堡".to_string(),
        "DevilSquare" => "恶魔广场".to_string(),
        "ChaosCastle" => "赤色要塞".to_string(),
        "IllusionTemple" => "幻影寺院".to_string(),
        "DoubleGoer" | "DoppelGanger" => "生魂广场".to_string(),
        "ImperialGuardian" => "帝国要塞".to_string(),
        other => other.to_string(),
    }
}

pub fn event_name_zh(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("blood castle") {
        "血色城堡".to_string()
    } else if lower.contains("devil square") {
        "恶魔广场".to_string()
    } else if lower.contains("chaos castle") {
        "赤色要塞".to_string()
    } else if lower.contains("illusion temple") {
        "幻影寺院".to_string()
    } else if lower.contains("white wizard") {
        "白巫师入侵".to_string()
    } else if lower.contains("red dragon") {
        "火龙王入侵".to_string()
    } else if lower.contains("golden") {
        "黄金部队入侵".to_string()
    } else if lower.contains("happy hour") {
        "双倍经验欢乐时光".to_string()
    } else if lower.contains("crywolf") {
        "狼魂要塞攻防战".to_string()
    } else if lower.contains("castle siege") {
        "罗兰攻城战".to_string()
    } else if lower.contains("kanturu") {
        "坎特鲁噩梦塔".to_string()
    } else if lower.contains("raklion") || lower.contains("selupan") {
        "冰霜巨蛛事件".to_string()
    } else {
        name.to_string()
    }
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
    match t {
        "Option" => "追加属性".to_string(),
        "Excellent Option" => "卓越属性".to_string(),
        "Ancient Option" | "Ancient Bonus" => "套装属性".to_string(),
        "Wing Option" => "翅膀属性".to_string(),
        "Socket Option" => "荧光镶嵌".to_string(),
        "Socket Seed Sphere" => "莹之石属性".to_string(),
        "Harmony Option" => "再生强化".to_string(),
        "Guardian Option" => "380级强化".to_string(),
        "Luck (Critical Damage Chance 5%)" => "幸运（会心一击率 +5%）".to_string(),
        other => other.to_string(),
    }
}
