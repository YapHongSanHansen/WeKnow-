pub const SERVICES: &[(&str, &str, &str)] = &[
    ("banking", "Bank account setup", "银行开户陪同"),
    ("sim", "SIM card and mobile plan", "电话卡与手机套餐"),
    ("transport", "Transport and getting around", "交通出行"),
    ("shopping", "Essential shopping", "生活采购"),
    ("campus", "Campus and city orientation", "校园与城市导览"),
    ("healthcare", "GP registration", "注册家庭医生 (GP)"),
    ("accommodation", "Settling into accommodation", "住宿入住指引"),
    ("academic", "Study systems walkthrough", "学习系统上手"),
];

pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("cmn", "Mandarin", "普通话"),
    ("yue", "Cantonese", "粤语"),
    ("en", "English", "英语"),
    ("ms", "Malay", "马来语"),
    ("ko", "Korean", "韩语"),
    ("ja", "Japanese", "日语"),
];

pub const LOCATIONS: &[(&str, &str, &str)] = &[
    ("su", "Students' Union, Dunelm House", "学生会 Dunelm House"),
    ("library", "Bill Bryson Library, main entrance", "Bill Bryson 图书馆正门"),
    ("palatine", "Palatine Centre", "Palatine Centre 学生服务中心"),
    ("market", "Durham Market Place", "Durham 市集广场 (Market Place)"),
    ("station", "Durham railway station", "Durham 火车站"),
    ("bus", "Durham bus station", "Durham 汽车站"),
    ("online", "Online video call", "线上视频通话"),
];

pub const WEEKDAYS: &[(&str, &str, &str)] = &[
    ("0", "Monday", "周一"),
    ("1", "Tuesday", "周二"),
    ("2", "Wednesday", "周三"),
    ("3", "Thursday", "周四"),
    ("4", "Friday", "周五"),
    ("5", "Saturday", "周六"),
    ("6", "Sunday", "周日"),
];

pub const LEVELS: &[(&str, &str, &str)] = &[
    ("undergraduate", "Undergraduate", "本科"),
    ("masters", "Master's", "硕士"),
    ("phd", "PhD", "博士"),
    ("staff", "University staff", "学校职员"),
];

/// The two study levels students filter by. Profiles keep the exact level.
pub const STAGES: List = &[("undergraduate", "Undergraduate", "本科"), ("postgraduate", "Postgraduate", "研究生")];
pub fn stage(level: &str) -> &str {
    if matches!(level, "masters" | "phd") { "postgraduate" } else { level }
}

pub const GENDERS: &[(&str, &str, &str)] =
    &[("female", "Female", "女"), ("male", "Male", "男"), ("other", "Prefer not to say", "不愿透露")];

pub const DESCRIPTIONS: &[(&str, &str, &str)] = &[
    (
        "banking",
        "Go to your bank appointment together and understand the paperwork.",
        "陪你去银行预约，帮你看懂开户材料和流程。",
    ),
    ("sim", "Compare UK networks and set up a SIM at an official shop.", "比较英国各运营商，在官方门店办好电话卡。"),
    (
        "transport",
        "Buses, trains, railcards and the route to campus.",
        "公交、火车、Railcard 优惠卡，以及去校园的路线。",
    ),
    ("shopping", "Supermarkets, Asian groceries and what to buy in week one.", "超市、亚洲超市，以及第一周该买什么。"),
    (
        "campus",
        "Find your department, the library and the student services you will use.",
        "找到你的院系、图书馆和常用的学生服务点。",
    ),
    (
        "healthcare",
        "Register with a doctor and learn how NHS appointments work.",
        "注册家庭医生，了解 NHS 预约看病的流程。",
    ),
    (
        "accommodation",
        "Check-in day, bills and who to contact. Meetings stay in public places.",
        "入住当天的流程、账单和联系人。见面只在公共场所。",
    ),
    (
        "academic",
        "Timetable, online learning platform and library accounts. Not coursework help.",
        "课表、在线学习平台和图书馆账号。不提供作业代写或辅导。",
    ),
];

pub type List = &'static [(&'static str, &'static str, &'static str)];

pub fn label(list: List, id: &str, zh: bool) -> String {
    list.iter().find(|row| row.0 == id).map_or(id, |row| if zh { row.2 } else { row.1 }).to_owned()
}
