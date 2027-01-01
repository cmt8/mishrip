//! D-2465. CR 608.2b, 707.2, 708.2b, 708.5, 712.13 and 716.3d.
//! Invented scripts.
use card_model::{CardDefId, CardType, CounterKind, FaceDown, TurnUpKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat, layers::chars, player_view,
    seat_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moon Diver";
const DIVER:&str="Name:Test Moon Diver
ManaCost:0
Types:Creature Fish
PT:3/4
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Origin$ Any | Execute$ Hide | TriggerDescription$ Text.
SVar:Hide:DB$ SetState | Mode$ TurnFaceDown | TargetMin$ 0 | TargetMax$ K | ValidTgts$ Creature.tapped+!token | FaceDownSetType$ Horror & Creature | FaceDownPower$ 2 | FaceDownToughness$ 2
SVar:K:Count$Valid Creature.tapped+!token
AlternateMode:Adventure
Oracle:Turn any number of target tapped nontoken creatures face down as Horrors.

ALTERNATE

Name:Test Moon Chill
ManaCost:X U
Types:Sorcery Adventure
A:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SubAbility$ Chill
SVar:Chill:DB$ Pump | Defined$ Targeted | Duration$ Permanent | KW$ HIDDEN This card doesn't untap during your next untap step.
SVar:X:Count$xPaid
Oracle:Tap X target creatures. Each skips its next untap.";
const GUIDE: &str = "Name:Test Moon Guide\nManaCost:U\nTypes:Artifact Creature Bird\nPT:4/4\nK:Flying\nK:Morph:U\nOracle:Text.";
const SCOUT: &str = "Name:Test Moon Scout\nManaCost:0\nTypes:Creature Scout\nPT:3/3\n\
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ TurnFaceDown\nOracle:Text.";
const BEAST: &str = "Name:Test Moon Beast
ManaCost:2
Types:Creature Beast
PT:3/2
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Moon Titan
ManaCost:no cost
Types:Creature Giant
PT:6/6
Oracle:Text.";
const WAKE: &str = "Name:Test Moon Wake\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature\nOracle:Text.";
const ECHO: &str = "Name:Test Moon Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[DIVER, GUIDE, SCOUT, BEAST, WAKE, ECHO], &[]),
        2465,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &[NAME, "Test Moon Wake", "Test Moon Echo"]);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

fn targets(s: &mut Script, ids: &[ObjectId]) {
    let choices = ids
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(*id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(choices));
}

fn horror(s: &Script, id: ObjectId, size: i32) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Creature) && !c.is(CardType::Artifact));
    assert_eq!(c.subtypes, ["Horror"]);
    assert_eq!((c.power, c.toughness), (Some(size), Some(size)));
    assert!(c.name.is_empty() && c.mana_cost.is_none() && c.colors.is_empty());
    assert!(c.abilities.is_empty() && c.keywords.is_empty());
}

#[test]
fn adventure_and_entry_have_independent_targets_and_recheck_tapped_status() {
    let mut sc = scene();
    let first = sc.card(B, Battlefield, "Test Moon Guide");
    let second = sc.card(B, Battlefield, "Test Moon Scout");
    let other = sc.card(A, Battlefield, "Test Moon Guide");
    let token = sc.card(B, Battlefield, "Test Moon Guide");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.tapped(token);
    sc.tapped(other);
    sc.counters(first, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("any number")
            && text.contains("tapped")
            && text.contains("nontoken")
            && text.contains("2/2 horror"),
        "{text}"
    );
    s.cast_face("Test Moon Chill").x(2);
    targets(&mut s, &[first, second]);
    s.pay().pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    for id in [first, second] {
        assert!(
            player_view(&s.st, A)
                .lasting
                .iter()
                .any(|e| e.about == Some(id))
        );
    }
    s.cast(NAME).pass_all();
    assert_eq!(s.options().len(), 3);
    targets(&mut s, &[first, other, second]);
    s.cast("Test Moon Wake").target_object(second).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.st.object(token).face_down.is_none());
    assert!(s.st.object(second).face_down.is_none() && !s.st.object(second).tapped);
    for (id, size) in [(first, 3), (other, 2)] {
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Horror));
        assert!(s.st.object(id).tapped);
        horror(&s, id, size);
    }
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        let view = seat_view(&s.st, seat);
        let obj = view.battlefield.iter().find(|o| o.id == first).unwrap();
        assert_eq!(obj.card, CardDefId::FACE_DOWN_HORROR);
        assert_eq!(
            obj.underneath,
            (seat == Seat::Player(B)).then_some(s.st.object(first).card)
        );
    }
}

#[test]
fn copies_get_only_the_copiable_horror_face_and_morph_still_works() {
    let mut sc = scene();
    let guide = sc.card(A, Battlefield, "Test Moon Guide");
    sc.tapped(guide);
    sc.counters(guide, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    targets(&mut s, &[guide]);
    s.pass_all()
        .cast("Test Moon Echo")
        .target_object(guide)
        .pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    assert!(s.st.object(copy).face_down.is_none());
    horror(&s, copy, 2);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::ManaCost,..} if *object==guide)));
    s.pick("morph",|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::Morph,..}if *object==guide)).pay();
    assert_eq!(chars(&s.st, guide).power, Some(5));
    horror(&s, copy, 2);
}

#[test]
fn double_faced_and_already_face_down_stay_unchanged_even_when_targeted() {
    for none in [false, true] {
        let mut sc = scene();
        let scout = sc.card(A, Battlefield, "Test Moon Scout");
        let beast = sc.card(B, Battlefield, "Test Moon Beast");
        let guide = sc.card(A, Battlefield, "Test Moon Guide");
        for id in [scout, beast, guide] {
            sc.tapped(id);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Moon Scout")
            .pay()
            .pass_all()
            .cast(NAME)
            .pass_all();
        if none {
            targets(&mut s, &[]);
        } else {
            targets(&mut s, &[scout, beast, guide]);
        }
        s.pass_all();
        assert_eq!(s.st.object(scout).face_down, Some(FaceDown::Turned));
        assert!(s.st.object(beast).face_down.is_none());
        assert_eq!(
            s.st.object(guide).face_down,
            (!none).then_some(FaceDown::Horror)
        );
    }
}

#[test]
fn other_templates_and_unmatched_target_counts_remain_blocked() {
    for bad in [
        DIVER.replace("Horror & Creature", "Elf & Creature"),
        DIVER.replace("FaceDownPower$ 2", "FaceDownPower$ 3"),
        DIVER.replace(
            "K:Count$Valid Creature.tapped+!token",
            "K:Count$Valid Creature",
        ),
        DIVER.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
