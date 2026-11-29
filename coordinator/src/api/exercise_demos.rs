//! Curated sources: https://www.youtube.com/watch?v=<video_id>.
//! Titles and creators are retained here for review; only IDs leave the API.
//!
//! Pick the shortest video that still shows full form: ideally ≤ 60 s and at
//! most 2 min, landscape (the player is 16:9), ≥ 1080p, ≥ 100k views with a
//! high like count from an established creator, embeddable and not
//! age-restricted. Cardio has no demos. Keys are media keys (see
//! `media::media_key`); `media::for_exercise` also tries the name without
//! parenthesized qualifiers and each "or" alternative. Last checked 2026-11-29.
struct Demo {
    keys: &'static [&'static str],
    video_id: &'static str,
    _title: &'static str,
    _creator: &'static str,
}

const DEMOS: &[Demo] = &[
    Demo {
        keys: &["benchpress", "barbellbenchpress"],
        video_id: "SCVCLChPQFY",
        _title: "The Bench Press",
        _creator: "CrossFit",
    },
    Demo {
        keys: &[
            "dumbbellbenchpress",
            "flatdumbbellbenchpress",
            "dumbbellchestpress",
        ],
        video_id: "O7ECGhZj_Hc",
        _title: "How to do flat dumbbell bench press",
        _creator: "Jay",
    },
    Demo {
        keys: &[
            "inclinedumbbellbenchpress",
            "inclinedumbbellpress",
            "dumbbellinclinebenchpress",
            "dumbbellinclinepress",
        ],
        video_id: "qSmo-8QapTg",
        _title: "Incline Dumbbell Bench Press - Chest Exercise",
        _creator: "MyTraining App",
    },
    Demo {
        keys: &[
            "chestpress",
            "chestpressmachine",
            "machinechestpress",
            "seatedchestpress",
            "benchpressselectorized",
        ],
        video_id: "sqNwDkUU_Ps",
        _title: "How To Use The Chest Press Machine",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "machinefly",
            "machineflye",
            "chestfly",
            "chestflymachine",
            "machinechestfly",
            "pecdeck",
            "pecdeckfly",
        ],
        video_id: "eGjt4lk6g34",
        _title: "How To Use The Chest Fly Machine",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "legpress",
            "seatedlegpress",
            "legpressmachine",
            "machinelegpress",
        ],
        video_id: "8EMbB0tCn7Q",
        _title: "HOW TO: Seated Leg Press",
        _creator: "Goodlife Health Clubs",
    },
    Demo {
        keys: &[
            "latpulldown",
            "latpulldowns",
            "latpulldownwidegrip",
            "widegriplatpulldown",
        ],
        video_id: "qMLOzlpHvDk",
        _title: "Lat pulldowns should only be done like this",
        _creator: "mountaindog1",
    },
    Demo {
        keys: &["pullup", "pullups", "strictpullup"],
        video_id: "HRV5YKKaeVw",
        _title: "The Strict Pull-Up",
        _creator: "CrossFit",
    },
    Demo {
        keys: &[
            "seatedrow",
            "cablerow",
            "seatedcablerow",
            "seatedcablerows",
            "lowcablerow",
        ],
        video_id: "NYok5zjbDcw",
        _title: "the correct way to do a low cable row for max gains",
        _creator: "mountaindog1",
    },
    Demo {
        keys: &["seatedrowmachine", "machineseatedrow", "machinerow"],
        video_id: "TeFo51Q_Nsc",
        _title: "How To Use The Seated Row Machine",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "dumbbellrow",
            "dumbbellrows",
            "onearmdumbbellrow",
            "singlearmdumbbellrow",
        ],
        video_id: "QBjaGx8mS1o",
        _title: "One Arm Dumbbell Row [BEST BACK EXERCISE]",
        _creator: "Seriously Strong Training",
    },
    Demo {
        keys: &[
            "barbellrow",
            "bentoverrow",
            "bentoverbarbellrow",
            "barbellbentoverrow",
        ],
        video_id: "qXrTDQG1oUQ",
        _title: "Bent-Over Barbell Row | Proper Form for a Bigger Back",
        _creator: "Moorefitcoach",
    },
    Demo {
        keys: &["facepull", "facepulls", "cablefacepull", "cablefacepulls"],
        video_id: "eTCBSFlCJ_s",
        _title: "How to do a Face Pull | Proper Form & Technique",
        _creator: "National Academy of Sports Medicine (NASM)",
    },
    Demo {
        keys: &[
            "shoulderpress",
            "dumbbellshoulderpress",
            "dumbbelloverheadpress",
            "seateddumbbellshoulderpress",
        ],
        video_id: "M2rwvNhTOu0",
        _title: "The Perfect Overhead Dumbbell Press",
        _creator: "3v",
    },
    Demo {
        keys: &["machineshoulderpress", "shoulderpressmachine"],
        video_id: "TnhIyp4kmO8",
        _title: "How To Use The Shoulder Press Machine",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "barbellshoulderpress",
            "overheadpress",
            "barbelloverheadpress",
            "militarypress",
        ],
        video_id: "ZXpdJOLNoWw",
        _title: "Barbell Overhead Press - How To",
        _creator: "Bobby Maximus",
    },
    Demo {
        keys: &[
            "lateralraise",
            "lateralraises",
            "dumbbelllateralraise",
            "dumbbelllateralraises",
            "sidelateralraise",
        ],
        video_id: "PzsMitRdI_8",
        _title: "How to do the DUMBBELL LATERAL RAISE! | 2 Minute Tutorial",
        _creator: "Max Euceda",
    },
    Demo {
        keys: &[
            "reardeltraise",
            "reardeltfly",
            "dumbbellreardeltraise",
            "dumbbellreardeltfly",
            "reversefly",
            "dumbbellreversefly",
            // As logged over Signal.
            "dumbbellrearfeltraise",
        ],
        video_id: "nlkF7_2O_Lw",
        _title: "How To Do A Rear Delt Fly",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "bicepcurl",
            "bicepcurls",
            "bicepscurl",
            "dumbbellcurl",
            "dumbbellcurls",
            "dumbbellbicepcurl",
            "dumbbellbicepcurls",
        ],
        video_id: "cBSD6mQIPQk",
        _title: "Dumbbell Bicep Curl",
        _creator: "Nuffield Health",
    },
    Demo {
        keys: &[
            "hammercurl",
            "hammercurls",
            "dumbbellhammercurl",
            "dumbbellhammercurls",
        ],
        video_id: "OPqe0kCxmR8",
        _title: "Dumbbell Hammer Curls Tutorial | CORRECT TECHNIQUE (!)",
        _creator: "One Minute Tutorial",
    },
    Demo {
        keys: &["barbellcurl", "barbellcurls", "barbellbicepcurl"],
        video_id: "JnLFSFurrqQ",
        _title: "Barbell Curl Normal Grip",
        _creator: "Renaissance Periodization",
    },
    Demo {
        keys: &[
            "overheadtricepsextension",
            "overheadtricepextension",
            "dumbbelltricepsextension",
            "dumbbelloverheadtricepsextension",
        ],
        video_id: "nRiJVZDpdL0",
        _title: "How to Do Triceps Dumbbell Extensions",
        _creator: "LIVESTRONG",
    },
    Demo {
        keys: &[
            "skullcrusher",
            "skullcrushers",
            "dumbbellskullcrusher",
            "dumbbellskullcrushers",
        ],
        video_id: "jO2Jl9eZpXk",
        _title: "Dumbbell Skull Crusher - OPEX Exercise Library",
        _creator: "OPEX Fitness",
    },
    Demo {
        keys: &["barbellsquat", "barbellbacksquat", "backsquat"],
        video_id: "ultWZbUMPL8",
        _title: "The Back Squat",
        _creator: "CrossFit",
    },
    Demo {
        keys: &["gobletsquat", "gobletsquats", "dumbbellgobletsquat"],
        video_id: "CkFzgR55gho",
        _title: "How to Perform Dumbbell Goblet Squat",
        _creator: "Physique Development",
    },
    Demo {
        keys: &[
            "bulgariansplitsquat",
            "bulgariansplitsquats",
            "dumbbellbulgariansplitsquat",
            "bulgariansplitsquatwithdumbbells",
        ],
        video_id: "vgn7bSXkgkA",
        _title: "How to do a Bulgarian Split Squat / Proper Setup",
        _creator: "Denvyr",
    },
    Demo {
        keys: &[
            "lunge",
            "lunges",
            "dumbbelllunge",
            "dumbbelllunges",
            "lungeswithdumbbells",
        ],
        video_id: "auyE2hZGB9k",
        _title: "Dumbbell Lunges - Thighs Exercise",
        _creator: "MyTraining App",
    },
    Demo {
        keys: &["deadlift", "barbelldeadlift", "conventionaldeadlift"],
        video_id: "1ZXobu7JvvE",
        _title: "The Deadlift",
        _creator: "CrossFit",
    },
    Demo {
        keys: &["romaniandeadlift", "barbellromaniandeadlift", "rdl"],
        video_id: "7j-2w4-P14I",
        _title: "Romanian Deadlift",
        _creator: "Nuffield Health",
    },
    Demo {
        keys: &["dumbbellromaniandeadlift", "dumbbellrdl"],
        video_id: "hQgFixeXdZo",
        _title: "Dumbbell Romanian (RDL) Deadlift | TECHNIQUE for Beginners",
        _creator: "Mike | J2FIT Strength & Conditioning",
    },
    Demo {
        keys: &["legcurl", "legcurls", "legcurlmachine", "seatedlegcurl"],
        video_id: "oFxEDkppbSQ",
        _title: "How to Seated Hamstring Machine Leg Curl",
        _creator: "Physique Development",
    },
    Demo {
        keys: &["lyinglegcurl", "lyinglegcurls", "lyinghamstringcurl"],
        video_id: "5xR8tvg4-yM",
        _title: "How to use the Lying Leg Curl Machine",
        _creator: "Wolfson College, Oxford",
    },
    Demo {
        keys: &["legextension", "legextensions", "legextensionmachine"],
        video_id: "4ZDm5EbiFI8",
        _title: "How To Do A Leg Extension",
        _creator: "PureGym",
    },
    Demo {
        keys: &[
            "calfraise",
            "calfraises",
            "dumbbellcalfraise",
            "dumbbellcalfraises",
            "standingcalfraise",
        ],
        video_id: "eMTy3qylqnE",
        _title: "Calf Raise Exercise Demo",
        _creator: "Redefined Health",
    },
    Demo {
        keys: &["plank", "forearmplank", "plankhold"],
        video_id: "pSHjTRCQxIw",
        _title: "How To: Plank",
        _creator: "ScottHermanFitness",
    },
    Demo {
        keys: &["russiantwist", "russiantwists"],
        video_id: "DJQGX2J4IVw",
        _title: "How to Do: RUSSIAN TWIST",
        _creator: "Leap Fitness",
    },
    Demo {
        keys: &["deadbug", "deadbugs"],
        video_id: "GbSC02oU3To",
        _title: "How to Do a Dead Bug: A Guide from Physical Therapists",
        _creator: "Hinge Health",
    },
    Demo {
        keys: &["birddog", "birddogs"],
        video_id: "QABW99qPiNM",
        _title: "Bird Dog Exercise | Improve Your Core and Balance",
        _creator: "Muscle & Motion",
    },
    Demo {
        keys: &["bicyclecrunch", "bicyclecrunches"],
        video_id: "eqg47ZuGZXQ",
        _title: "Strengthening the core: Bicycle Crunch",
        _creator: "UCLA Health",
    },
    Demo {
        keys: &["wallsit", "wallsits"],
        video_id: "-cdph8hv0O0",
        _title: "Wall Sit",
        _creator: "FitnessBlender",
    },
];

pub(super) fn for_key(key: &str) -> Option<&'static str> {
    DEMOS
        .iter()
        .find(|demo| demo.keys.contains(&key))
        .map(|demo| demo.video_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_keys_are_unique_canonical_and_ids_are_well_formed() {
        let mut keys = HashSet::new();
        let mut ids = HashSet::new();
        for demo in DEMOS {
            assert!(super::super::media::valid_youtube_id(demo.video_id));
            assert!(ids.insert(demo.video_id), "{}", demo.video_id);
            for key in demo.keys {
                assert_eq!(super::super::media::media_key(key), *key);
                assert!(keys.insert(*key), "{key}");
            }
        }
    }
}
