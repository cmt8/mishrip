//! D-186. CR 205.2b, 611.2c, 611.3a, 614.5 (2026-11-06).
//! Invented scripts. See docs/rules-notes/d186-permanent-unions.md.
use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KITE: &str = "Name:Test Dawn Kite\nManaCost:0\nTypes:Artifact Creature Bird\nPT:2/4\nK:Flying\nOracle:Flying";
const GULL: &str =
    "Name:Test Dawn Gull\nManaCost:0\nTypes:Creature Bird\nPT:2/4\nK:Flying\nOracle:Flying";
const DRUM: &str = "Name:Test Dawn Drum\nManaCost:0\nTypes:Artifact\nOracle:";
const BEAR: &str = "Name:Test Dawn Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/4\nOracle:";
const CUB: &str = "Name:Test Dawn Cub\nManaCost:0\nTypes:Artifact Creature Bear\nPT:2/4\nOracle:";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![KITE, GULL, DRUM, BEAR, CUB];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        186,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}
fn power(s: &Script, id: ObjectId) -> i32 {
    chars(&s.st, id).power.unwrap()
}
fn script(name: &str, body: &str) -> String {
    format!(
        "Name:{name}\nManaCost:0\nTypes:Instant\nA:SP$ {body} | SpellDescription$ Text.\nOracle:Text."
    )
}

#[test]
fn a_filter_with_untied_properties_never_combines_them_across_branches() {
    let banner = "Name:Test Dawn Banner\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl,Bird.YouCtrl | AddKeyword$ Haste | AddPower$ 1 | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[banner]);
    sc.card(P, Zone::Battlefield, "Test Dawn Banner");
    let id = sc.cards(
        P,
        Zone::Battlefield,
        &[
            "Test Dawn Kite",
            "Test Dawn Gull",
            "Test Dawn Cub",
            "Test Dawn Bear",
            "Test Dawn Drum",
        ],
    );
    let them = sc.card(Q, Zone::Battlefield, "Test Dawn Kite");
    let s = Script::new(sc.build());
    for &id in &id[..3] {
        assert_eq!(power(&s, id), 3);
        assert!(chars(&s.st, id).has(Keyword::Haste));
    }
    for id in [id[3], id[4], them] {
        assert!(!chars(&s.st, id).has(Keyword::Haste));
    }
}

#[test]
fn other_excludes_the_source_from_only_that_alternative() {
    for kind in ["Bear", "Bear Bird"] {
        let banner = format!(
            "Name:Test Dawn Leader\nManaCost:0\nTypes:Creature {kind}\nPT:2/4\n\
        S:Mode$ Continuous | Affected$ Creature.Bear+Other+YouCtrl,Creature.Bird+YouCtrl | AddPower$ 2 | Description$ Text.\nOracle:Text."
        );
        let mut sc = scene(&[&banner]);
        let source = sc.card(P, Zone::Battlefield, "Test Dawn Leader");
        let other = sc.card(P, Zone::Battlefield, "Test Dawn Bear");
        let bird = sc.card(P, Zone::Battlefield, "Test Dawn Gull");
        let s = Script::new(sc.build());
        assert_eq!(power(&s, source), if kind == "Bear" { 2 } else { 4 });
        assert_eq!(power(&s, other), 4);
        assert_eq!(power(&s, bird), 4);
    }
}

#[test]
fn threshold_and_amount_count_a_permanent_only_once() {
    let watch = "Name:Test Dawn Ledger\nManaCost:0\nTypes:Creature Scout\nPT:1/2\n\
        S:Mode$ Continuous | Affected$ Card.Self | IsPresent$ Creature.Artifact+YouCtrl,Bird.YouCtrl | PresentCompare$ GE2 | AddPower$ 1 | Description$ Text.\nOracle:Text.";
    let count = "Name:Test Dawn Count\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
        SVar:X:Count$Valid Creature.Artifact+YouCtrl,Bird.YouCtrl\nOracle:Text.";
    let mut sc = scene(&[watch, count]);
    let watch = sc.card(P, Zone::Battlefield, "Test Dawn Ledger");
    sc.cards(P, Zone::Battlefield, &["Test Dawn Kite", "Test Dawn Drum"]);
    sc.card(Q, Zone::Battlefield, "Test Dawn Gull");
    sc.cards(P, Zone::Hand, &["Test Dawn Count", "Test Dawn Gull"]);
    let mut s = Script::new(sc.build());
    assert_eq!(power(&s, watch), 1);
    s.cast("Test Dawn Gull").pay().pass_all();
    assert_eq!(power(&s, watch), 2);
    s.cast("Test Dawn Count").pay().pass_all();
    assert_eq!(s.st.player(P).life, 42);
}

#[test]
fn one_damage_instruction_with_independent_controller_and_keyword_tests() {
    let blast = script(
        "Test Dawn Blast",
        "DamageAll | ValidCards$ Creature.YouCtrl+withoutFlying,Creature.YouDontCtrl | NumDmg$ 1",
    );
    let mut sc = scene(&[&blast]);
    let a = sc.card(P, Zone::Battlefield, "Test Dawn Gull");
    let b = sc.card(P, Zone::Battlefield, "Test Dawn Bear");
    let c = sc.card(Q, Zone::Battlefield, "Test Dawn Gull");
    let d = sc.card(Q, Zone::Battlefield, "Test Dawn Bear");
    sc.card(P, Zone::Hand, "Test Dawn Blast");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Blast").pay().pass_all();
    assert_eq!(s.st.object(a).damage_marked, 0);
    for id in [b, c, d] {
        assert_eq!(s.st.object(id).damage_marked, 1);
    }
}

#[test]
fn one_placement_per_permanent_and_one_replacement_per_placement() {
    let scale = "Name:Test Dawn Scale\nManaCost:0\nTypes:Enchantment\n\
       R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Artifact.YouCtrl+inZoneBattlefield,Bird.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ AddOne | Description$ Text.\n\
       SVar:AddOne:DB$ ReplaceCounter | ValidCounterType$ P1P1 | ChooseCounter$ True | Amount$ X\n\
       SVar:X:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";
    let aid = script(
        "Test Dawn Aid",
        "PutCounterAll | ValidCards$ Creature.Artifact+YouCtrl,Bird.YouCtrl | CounterType$ P1P1 | CounterNum$ 1",
    );
    let mut sc = scene(&[scale, &aid]);
    sc.card(P, Zone::Battlefield, "Test Dawn Scale");
    let a = sc.card(P, Zone::Battlefield, "Test Dawn Kite");
    let b = sc.card(P, Zone::Battlefield, "Test Dawn Gull");
    let c = sc.card(P, Zone::Battlefield, "Test Dawn Cub");
    let d = sc.card(P, Zone::Battlefield, "Test Dawn Drum");
    let e = sc.card(Q, Zone::Battlefield, "Test Dawn Kite");
    sc.card(P, Zone::Hand, "Test Dawn Aid");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Aid").pay().pass_all();
    for id in [a, b, c] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    }
    for id in [d, e] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    }
}

#[test]
fn permanent_entry_uses_the_prospective_controller_and_each_alternative() {
    let ward = "Name:Test Dawn Ward\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ Moved | ValidCard$ Creature.OppCtrl,Land.nonBasic+OppCtrl | Destination$ Battlefield | ReplaceWith$ ETBTapped | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
        SVar:ETBTapped:DB$ Tap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
    let land = "Name:Test Dawn Crossing\nManaCost:no cost\nTypes:Land\nOracle:";
    for (owner, name, bent) in [
        (P, "Test Dawn Bear", false),
        (Q, "Test Dawn Bear", true),
        (Q, "Test Dawn Crossing", true),
        (Q, "Forest", false),
        (Q, "Test Dawn Drum", false),
    ] {
        let mut sc = scene(&[ward, land]);
        sc.turn(owner, Step::PrecombatMain);
        sc.card(P, Zone::Battlefield, "Test Dawn Ward");
        sc.card(owner, Zone::Hand, name);
        let mut s = Script::new(sc.build());
        if name == "Forest" || name == "Test Dawn Crossing" {
            s.pick(
                name,
                |s, o| matches!(o,engine_core::OptionDesc::PlayLand{card} if s.name(*card)==name),
            );
        } else {
            s.cast(name).pay().pass_all();
        }
        let id = s.find(owner, Zone::Battlefield, name).unwrap();
        assert_eq!(s.st.object(id).tapped, bent, "{owner:?} {name}");
    }
}

#[test]
fn unions_reject_context_dependent_branches_and_invalid_layer_tests() {
    let pump = script(
        "Test Dawn Push",
        "PumpAll | ValidCards$ Creature.Artifact+YouCtrl,Bird.YouCtrl | NumAtt$ 1 | NumDef$ 1",
    );
    assert!(forge_test_blockers(&pump).is_empty());
    for bad in [
        pump.replace("Bird.YouCtrl","Card.Self"),
        pump.replace("Bird.YouCtrl","Card.IsRemembered"),
        pump.replace("Bird.YouCtrl","Card.ChosenType"),
        pump.replace("Bird.YouCtrl","Card.EnchantedBy"),
        pump.replace("Bird.YouCtrl","Card.willAttack"),
        pump.replace("Bird.YouCtrl","Card.wasCast"),
        "Name:Test Dawn Chill\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl+powerGE3,Land.YouCtrl | AddPower$ 2 | Description$ Text.\nOracle:Text.".into(),
    ]{
        assert!(!forge_test_blockers(&bad).is_empty(),"accepted {bad}");
    }
}

#[test]
fn cr_613_8_same_layer_dependencies_look_into_the_alternatives() {
    let first = "Name:Test Dawn Flame\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl,Bird.YouCtrl | AddType$ Dragon | Description$ Text.\nOracle:Text.";
    let second = "Name:Test Dawn Steel\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.Bear+YouCtrl | AddType$ Artifact | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[first, second]);
    sc.cards(
        P,
        Zone::Battlefield,
        &["Test Dawn Flame", "Test Dawn Steel"],
    );
    let friendly = sc.card(P, Zone::Battlefield, "Test Dawn Bear");
    let enemy = sc.card(Q, Zone::Battlefield, "Test Dawn Bear");
    let s = Script::new(sc.build());
    assert!(chars(&s.st, friendly).has_subtype("Dragon"));
    assert!(!chars(&s.st, enemy).has_subtype("Dragon"));
}

#[test]
fn cr_611_2c_a_resolving_pump_locks_in_one_set() {
    let pump = script(
        "Test Dawn Push",
        "PumpAll | ValidCards$ Creature.Artifact+YouCtrl,Bird.YouCtrl | NumAtt$ 1 | NumDef$ 1",
    );
    let mut sc = scene(&[&pump]);
    let early = sc.card(P, Zone::Battlefield, "Test Dawn Kite");
    sc.cards(P, Zone::Hand, &["Test Dawn Push", "Test Dawn Gull"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Push").pay().pass_all();
    s.cast("Test Dawn Gull").pay().pass_all();
    let late = s.find(P, Zone::Battlefield, "Test Dawn Gull").unwrap();
    assert_eq!(power(&s, early), 3);
    assert_eq!(power(&s, late), 2);
}

#[test]
fn sacrifice_prompt_keeps_the_targeted_players_own_choices() {
    use engine_core::{OptionDesc, Primitive};
    let bargain = script(
        "Test Dawn Bargain",
        "Sacrifice | ValidTgts$ Player | SacValid$ Creature.Artifact,Bird | Optional$ True | SacMessage$ an artifact creature or a Bird",
    );
    let mut sc = scene(&[&bargain]);
    sc.card(P, Zone::Battlefield, "Test Dawn Kite");
    let ids = sc.cards(
        Q,
        Zone::Battlefield,
        &[
            "Test Dawn Kite",
            "Test Dawn Gull",
            "Test Dawn Cub",
            "Test Dawn Drum",
        ],
    );
    sc.card(P, Zone::Hand, "Test Dawn Bargain");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Bargain")
        .target_player(Q)
        .pay()
        .pass_all();
    assert_eq!(s.who(), Q);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 3);
    for &card in &ids[..3] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    s.pick("both", |_, o| *o == OptionDesc::Card { card: ids[0] });
    assert!(s.find(Q, Zone::Graveyard, "Test Dawn Kite").is_some());
    assert!(s.find(P, Zone::Battlefield, "Test Dawn Kite").is_some());
}

#[test]
fn a_text_only_plot_booster_instruction_stays_blocked() {
    let spell = script(
        "Test Dawn Oath",
        "DamageAll | ValidCards$ Creature.withoutFlying,Planeswalker | NumDmg$ 2",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:It deals 2 damage. Open the \"Test\" plot booster.",
    );
    assert!(
        forge_test_blockers(&spell)
            .iter()
            .any(|x| x.contains("plot booster"))
    );
}

#[test]
fn cr_308_2_a_bare_creature_subtype_includes_kindred_permanents() {
    let song = "Name:Test Dawn Song\nManaCost:0\nTypes:Kindred Enchantment Bird\nOracle:";
    for (branch, gain) in [("Bird", 1), ("Creature.Bird", 0)] {
        let count = format!(
            "Name:Test Dawn Count\nManaCost:0\nTypes:Instant\n\
            A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
            SVar:X:Count$Valid Creature.Artifact+YouCtrl,{branch}.YouCtrl\nOracle:Text."
        );
        let mut sc = scene(&[song, &count]);
        sc.card(P, Zone::Battlefield, "Test Dawn Song");
        sc.card(P, Zone::Hand, "Test Dawn Count");
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn Count").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + gain);
    }
}
