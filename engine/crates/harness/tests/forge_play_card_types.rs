//! D-2262. Card plays, token replacements and a lasting group goad.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Flock Caller";
const CALL:&str="Name:Test Flock Caller
ManaCost:0
Types:Artifact Creature Scout
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Create | TriggerDescription$ Text.
T:Mode$ SpellCast | ValidCard$ Card.numTypesGE2 | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Create | Secondary$ True
T:Mode$ LandPlayed | ValidCard$ Land.numTypesGE2+YouCtrl | TriggerZones$ Battlefield | Execute$ Create | Secondary$ True
SVar:Create:DB$ Token | TokenScript$ test_hawk | TokenTapped$ True | TokenOwner$ Player | RememberTokens$ True | SubAbility$ Attack
SVar:Attack:DB$ Goad | Defined$ Remembered | Duration$ Permanent | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const HAWK: &str =
    "Name:Test Hawk\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const FOX: &str = "Name:Test Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:3/2\nOracle:";
const LAND: &str = "Name:Test Flock Gate\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const PLAIN: &str =
    "Name:Test Flock Path\nManaCost:no cost\nTypes:Legendary Land Forest Island\nOracle:";
const TWO: &str = "Name:Test Flock Beacon\nManaCost:0\nTypes:Enchantment Artifact\nOracle:";
const THREE: &str =
    "Name:Test Flock Clock\nManaCost:0\nTypes:Artifact Enchantment Creature Bird\nPT:2/3\nOracle:";
const ONE: &str =
    "Name:Test Flock Captain\nManaCost:0\nTypes:Legendary Creature Human Scout\nPT:1/3\nOracle:";
const KIN: &str = "Name:Test Flock Song\nManaCost:0\nTypes:Kindred Instant Bird\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Flock Bridge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Flock End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Flock Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TUTOR: &str = "Name:Test Flock Tutor\nManaCost:0\nTypes:Creature Bird Wizard\nPT:1/1\nK:ETBReplacement:Other:Enter\nSVar:Enter:DB$ AlterAttribute | Attributes$ Prepared | SpellDescription$ Text.\nAlternateMode:Prepare\nOracle:Text.\n\nALTERNATE\n\nName:Test Flock Lesson\nManaCost:0\nTypes:Kindred Instant Bird\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(caller: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![caller, LAND, PLAIN, TWO, THREE, ONE, KIN, PUT, KILL, COPY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[("test_hawk", HAWK), ("test_fox", FOX)]),
        2262,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn tokens(s: &Script, player: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            let o = s.st.object(id);
            o.is_token && o.owner == player
        })
        .collect()
}
fn group(s: &Script, by: PlayerId, player: PlayerId, n: usize) {
    let view = player_view(&s.st, B);
    let ids = tokens(s, player);
    assert_eq!(ids.len(), n);
    for id in ids {
        let o = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(o.controller, player);
        assert_eq!(o.goaded, [by]);
        assert!(o.tapped);
    }
}
#[test]
fn cr_701_18b_play_the_card_or_just_put_it_onto_the_battlefield() {
    for (name, play, hits) in [
        ("Test Flock Gate", true, 1),
        ("Test Flock Path", true, 0),
        ("Test Flock Gate", false, 0),
    ] {
        let mut sc = scene(CALL, &[]);
        sc.card(A, Battlefield, NAME);
        let card = sc.card(A, Hand, name);
        sc.card(A, Hand, "Test Flock Bridge");
        let mut s = Script::new(sc.build());
        if play {
            s.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
        } else {
            s.cast("Test Flock Bridge")
                .pass_all()
                .pick("land", |_, o| *o == OptionDesc::Card { card });
        }
        assert_eq!(s.st.stack.len(), hits);
        if hits > 0 {
            s.pass_all();
        }
        for p in [A, B, C] {
            group(&s, A, p, hits);
        }
    }
}
#[test]
fn cr_205_2a_distinct_types_on_the_spell_and_only_your_plays() {
    for (name, minimum, hits) in [
        ("Test Flock Captain", 2, 0),
        ("Test Flock Beacon", 2, 1),
        ("Test Flock Clock", 2, 1),
        ("Test Flock Song", 2, 1),
        ("Test Flock Song", 3, 0),
        ("Test Flock Clock", 3, 1),
    ] {
        let mut sc = scene(
            &CALL.replace("numTypesGE2", &format!("numTypesGE{minimum}")),
            &[],
        );
        sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, name);
        sc.card(B, Hand, "Test Flock Song");
        let mut s = Script::new(sc.build());
        s.cast(name);
        assert_eq!(s.st.stack.len(), 1 + hits, "{name}");
        s.pass().cast("Test Flock Song");
        assert_eq!(s.st.stack.len(), 2 + hits);
        s.pass_all();
        if hits > 0 {
            s.pass_all();
        }
        for p in [A, B, C] {
            group(&s, A, p, hits);
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn cr_108_2_a_cast_copy_is_a_spell_but_not_a_played_card() {
    let mut sc = scene(CALL, &[TUTOR]);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Flock Tutor");
    let mut s = Script::new(sc.build());
    s.cast("Test Flock Tutor")
        .pass_all()
        .cast("Test Flock Lesson");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    group(&s, A, A, 0);
}
#[test]
fn cr_701_7_goad_actual_tokens_and_keep_the_ability_controller_after_departure() {
    for (outcome, n) in [
        ("Amount", 2),
        ("AddToken | Amount$ 1 | TokenScript$ test_fox", 2),
        ("ReplaceToken | TokenScript$ test_fox", 1),
    ] {
        let change = format!(
            "Name:Test Flock Wind\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Change | Description$ Text.\nSVar:Change:DB$ ReplaceToken | Type$ {outcome}\nOracle:Text."
        );
        let mut sc = scene(CALL, &[&change]);
        sc.cards(A, Hand, &[NAME, "Test Flock End", "Test Flock Mirror"]);
        sc.card(C, Battlefield, "Test Flock Wind");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("whenever you play a card with two or more card types")
                && text.contains("each player creates a tapped")
                && text.contains("goaded for the rest of the game"),
            "{text}"
        );
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Flock End").target_object(id).pass_all();
        assert!(!s.st.still_there(id));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut replay] {
            s.pass_all();
            group(s, A, A, 1);
            group(s, A, B, 1);
            group(s, A, C, n);
            let bird = tokens(s, B)[0];
            assert!(chars(&s.st, bird).has(Keyword::Flying));
            assert_eq!(
                tokens(s, C)
                    .iter()
                    .any(|&id| !chars(&s.st, id).has(Keyword::Flying)),
                outcome != "Amount"
            );
            s.cast("Test Flock Mirror").target_object(bird).pass_all();
            let copy = tokens(s, A)[1];
            let view = player_view(&s.st, A);
            let mirror = view.battlefield.iter().find(|o| o.id == copy).unwrap();
            assert!(mirror.goaded.is_empty() && !mirror.tapped);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_701_15b_repeat_attacks_after_the_goading_players_next_turn() {
    let mut sc = scene(CALL, &[]);
    sc.cards(A, Hand, &[NAME, "Test Flock End"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Flock End").target_object(id).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        for owner in [B, C, A, B] {
            for _ in 0..60 {
                match s.kind() {
                    ChoiceKind::DeclareAttackers => break,
                    ChoiceKind::DeclareBlockers => {
                        s.respond(Response::Pick(Vec::new()));
                    }
                    _ => {
                        s.pass_all();
                    }
                }
            }
            assert_eq!(s.who(), owner);
            let attacker = tokens(s, owner)[0];
            let defenders = match owner {
                A => vec![B, C],
                B => vec![C],
                _ => vec![B],
            };
            assert_eq!(
                s.options(),
                defenders
                    .into_iter()
                    .map(|defender| OptionDesc::Attack { attacker, defender })
                    .collect::<Vec<_>>()
            );
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            s.respond(Response::Pick(vec![0]));
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn reject_unpaired_events_and_different_recipients() {
    let check = |card: &str| forge_test_blockers_with_tokens(card, &[("test_hawk", HAWK)]);
    assert_eq!(check(CALL), Vec::<String>::new());
    for bad in [
        CALL.replace("Land.numTypesGE2", "Land.numTypesGE3"),
        CALL.replace("Card.numTypesGE2", "Card.numTypesEQ2"),
        CALL.replace("numTypesGE2", "numTypesGE0"),
        CALL.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        CALL.replace("TokenOwner$ Player", "TokenOwner$ Opponent"),
        CALL.replace("RememberTokens$ True", "RememberTokens$ False"),
        CALL.replace("Defined$ Remembered", "Defined$ Self"),
        CALL.replace("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        CALL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}
