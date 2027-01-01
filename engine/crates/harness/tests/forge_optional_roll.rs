//! D-841. CR 508.4, 706.3–4. Invented scripts.
use card_model::{Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Swift Lynx";
const LYNX: &str = "Name:Test Swift Lynx\nManaCost:3 R\nTypes:Legendary Creature Cat\nPT:2/2\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Plan | TriggerDescription$ Text.\n\
SVar:Plan:DB$ Repeat | ValidTgts$ Creature.YouCtrl | RepeatSubAbility$ Throw | RepeatCheckSVar$ More | RepeatSVarCompare$ GT0 | RepeatOptional$ True\n\
SVar:Throw:DB$ RollDice | Sides$ 4 | ResultSubAbilities$ 1-2:Once,3-4:Again\n\
SVar:Once:DB$ CopyPermanent | Defined$ Targeted | TokenTapped$ True | TokenAttacking$ True | NonLegendary$ True | AddTriggers$ Sunset | AddSVars$ Go | SubAbility$ Halt\n\
SVar:Again:DB$ CopyPermanent | Defined$ Targeted | TokenTapped$ True | TokenAttacking$ True | NonLegendary$ True | AddTriggers$ Sunset | AddSVars$ Go | SubAbility$ Continue\n\
SVar:Halt:DB$ StoreSVar | SVar$ More | Type$ Number | Expression$ 0\n\
SVar:Continue:DB$ StoreSVar | SVar$ More | Type$ Number | Expression$ 1\n\
SVar:Sunset:Mode$ Phase | Phase$ EndCombat | TriggerZones$ Battlefield | Execute$ Go | TriggerDescription$ Text.\n\
SVar:Go:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Exile\n\
SVar:More:Number$1\n\
Oracle:Whenever Test Swift Lynx attacks, choose target creature you control, then roll a d4.";
const OWL: &str =
    "Name:Test Swift Owl\nManaCost:U\nTypes:Legendary Creature Bird\nPT:1/2\nOracle:Text.";
const KILL: &str = "Name:Test Swift Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Swift Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Swift Twin\nManaCost:1 G\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn attack(seed: u64, players: u8, doubled: bool, copy_self: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[LYNX, OWL, KILL, COPY, DOUBLE], &[]),
        seed,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, NAME);
    let owl = sc.card(A, Battlefield, "Test Swift Owl");
    sc.card(A, Hand, "Test Swift Echo");
    sc.card(B, Hand, "Test Swift Fall");
    if doubled {
        sc.card(A, Battlefield, "Test Swift Twin");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    for phrase in [
        "target creature you control",
        "roll a d4",
        "tapped",
        "attacking",
        "end of combat",
        "exile",
        "You may roll again",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.target_object(if copy_self { attacker } else { owl });
    assert_eq!(s.st.stack.len(), 1);
    assert!(rolls(&s).is_empty());
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn rolls(s: &Script) -> Vec<u32> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player: A,
                sides: 4,
                natural,
                modifier: 0,
            } => Some(natural[0]),
            _ => None,
        })
        .collect()
}
fn decline(s: &mut Script) {
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("stop", |_, o| *o == OptionDesc::Decline);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
fn end_combat(s: &mut Script) {
    for _ in 0..60 {
        if s.st.turn.step == Step::EndOfCombat && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("end of combat");
}

#[test]
fn one_target_then_one_roll_and_only_the_high_range_can_continue() {
    let mut seen = [false; 4];
    for seed in 0..80 {
        let mut s = attack(seed, 2, false, true);
        s.pass_all();
        let faces = rolls(&s);
        assert_eq!(faces.len(), 1);
        seen[(faces[0] - 1) as usize] = true;
        assert_eq!(s.kind() == ChoiceKind::MayAbility, faces[0] >= 3);
        assert_eq!(tokens(&s).len(), 1);
        let copy = tokens(&s)[0];
        assert!(s.st.object(copy).tapped);
        assert_eq!(chars(&s.st, copy).name, NAME);
        assert!(
            !chars(&s.st, copy)
                .supertypes
                .contains(&Supertype::Legendary)
        );
        assert_eq!(
            s.count(
                |e| matches!(e,Event::EnteredAttacking{attacker,defender:B,..}if *attacker==copy)
            ),
            1
        );
        decline(&mut s);
        assert_eq!(rolls(&s), faces);
        if seen.iter().all(|x| *x) {
            break;
        }
    }
    assert!(seen.iter().all(|x| *x));
}

#[test]
fn accepting_a_repeat_replays_the_same_table_without_retargeting() {
    let mut s = (0..30)
        .find_map(|seed| {
            let mut s = attack(seed, 2, false, false);
            s.pass_all();
            (s.kind() == ChoiceKind::MayAbility).then_some(s)
        })
        .unwrap();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        assert_eq!(g.who(), A);
        g.pick("again", |_, o| *o == OptionDesc::Accept);
        decline(g);
        assert_eq!(tokens(g).len(), 2);
        assert!(
            tokens(g)
                .iter()
                .all(|&id| chars(&g.st, id).name == "Test Swift Owl")
        );
        end_combat(g);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert!(tokens(g).is_empty());
        assert!(g.find(A, Battlefield, "Test Swift Owl").is_some());
    }
    assert_eq!(rolls(&s).len(), 2);
    assert_eq!(&s.events[mark..], &restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn each_replacement_copy_chooses_its_own_defender_before_another_roll() {
    let mut s = attack(4, 3, true, false);
    s.pass_all();
    for defender in [C, B] {
        assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
        s.pick(
            "defend",
            |_, o| matches!(o,OptionDesc::Attack{defender:d,..}if *d==defender),
        );
    }
    decline(&mut s);
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(rolls(&s).len(), 1);
    for defender in [B, C] {
        assert_eq!(
            s.count(|e| matches!(e,Event::EnteredAttacking{defender:d,..}if *d==defender)),
            1
        );
    }
}

#[test]
fn a_copy_of_the_copy_inherits_its_own_end_of_combat_trigger() {
    let mut s = attack(0, 2, false, false);
    s.pass_all();
    decline(&mut s);
    let original = tokens(&s)[0];
    s.cast("Test Swift Echo").target_object(original).pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 1);
    end_combat(&mut s);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn illegal_target_means_no_roll() {
    let mut s = attack(2, 2, false, false);
    s.pass()
        .cast("Test Swift Fall")
        .target("Test Swift Owl")
        .pass_all()
        .pass_all();
    assert!(rolls(&s).is_empty() && tokens(&s).is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn partial_tables_other_stores_and_implicit_repeats_stay_blocked() {
    for bad in [
        LYNX.replace("3-4:Again", "4:Again"),
        LYNX.replace("3-4:Again", "2-4:Again"),
        LYNX.replace("3-4:Again", "3-5:Again"),
        LYNX.replace("SVar$ More | Type$", "SVar$ Other | Type$"),
        LYNX.replace("Expression$ 0", "Expression$ X"),
        LYNX.replace("Expression$ 0", "Expression$ 1"),
        LYNX.replace("RepeatOptional$ True", "RepeatOptional$ False"),
        LYNX.replace("TokenAttacking$ True", "TokenAttacking$ False"),
        LYNX.replace("AddSVars$ Go", "AddSVars$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
