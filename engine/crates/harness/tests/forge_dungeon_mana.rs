//! D-1883. CR 309, 601.3e, 602.1b, 608.2g and 727.
use card_model::{UndercityRoom as Room, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Colorless,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hollow Scroll";
const QUILL: &str = "Test Hollow Quill";
const CALL: &str = "Test Hollow Trail";
const TOME: &str = "Name:Test Hollow Scroll\nManaCost:0\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ C | Amount$ Bonus | SpellDescription$ Text.\n\
SVar:Bonus:Count$Initiative.2.1\n\
A:AB$ DigUntil | Cost$ 3 T | Valid$ Card.nonLand | ValidDescription$ nonland | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Try | CheckSVar$ Done | NoPutDesc$ True | SpellDescription$ Text.\n\
SVar:Try:DB$ Play | Defined$ Remembered | DefinedDesc$ a card | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Done:DungeonsCompleted$Amount\nOracle:Text.";
const GAIN: &str = "Name:Test Hollow Quill\nManaCost:17\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Hollow Trail\nManaCost:0\nTypes:Instant\nA:SP$ TakeInitiative | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Hollow Crown\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Land.YouCtrl | SpellDescription$ Text.\nOracle:Put target land you control on top of its owner's library.";
const BEE: &str = "Name:Test Hollow Bee\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const TOKENS: &[(&str, &str)] = &[
    (
        "c_a_treasure_sac",
        "Name:Test Hollow Cache\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:Text.",
    ),
    (
        "b_4_1_skeleton_menace",
        "Name:Test Hollow Guard\nManaCost:no cost\nColors:black\nTypes:Creature Skeleton\nPT:4/1\nK:Menace\nOracle:Text.",
    ),
];
fn scene(gain: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOME, TAKE, RETURN, GAIN, BEE], TOKENS),
        1883,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Hollow Bee");
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.cards(A, Hand, &[CALL; 5]);
    sc.card(A, Hand, "Test Hollow Crown");
    sc.library(A, "Forest", 9);
    if gain {
        sc.library(A, QUILL, 6);
    }
    sc.library(B, "Forest", 10);
    Script::new(sc.build())
}
fn enter(s: &mut Script) {
    s.cast(CALL)
        .pass_all()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
}
fn choose(s: &mut Script, next: Room) {
    s.cast(CALL).pass_all().pass_all().pick(
        "passage",
        |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(next.name())),
    );
}
fn available(s: &Script) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==NAME))
}
#[test]
fn initiative_changes_mana_output_but_is_not_a_completed_dungeon() {
    for enter_first in [false, true] {
        let mut s = scene(true);
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("initiative") && text.contains("completed a dungeon"),
            "{text}"
        );
        if enter_first {
            enter(&mut s);
        }
        assert!(!available(&s));
        s.tap(NAME, Colorless);
        assert_eq!(
            s.st.player(A).mana_pool.amounts[Colorless.index()],
            1 + u32::from(enter_first)
        );
    }
}
fn dig(gain: bool) -> Script {
    let mut s = scene(gain);
    enter(&mut s);
    choose(&mut s, Room::Forge);
    s.target("Test Hollow Bee").pass_all();
    choose(&mut s, Room::Trap);
    s.target_player(B).pass_all();
    for _ in 0..2 {
        s.cast(CALL).pass_all().pass_all().pass_all();
    }
    assert_eq!(s.st.player(A).completed_dungeons, 1);
    assert!(available(&s));
    s.cast("Test Hollow Crown").target("Forest").pass_all();
    s.activate(NAME).pay().pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
    s
}
#[test]
fn the_first_nonland_is_optional_and_exile_is_permanent() {
    let s = dig(true);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("wrong cards")
    };
    assert_eq!(s.name(*card), QUILL);
    for cast in [true, false] {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        let life = game.st.player(A).life;
        if cast {
            game.respond(Response::Pick(vec![0])).pass_all();
        } else {
            game.respond(Response::Pick(vec![]));
        }
        assert_eq!(game.st.player(A).life, life + if cast { 3 } else { 0 });
        assert!(game.find(A, Exile, "Forest").is_some());
        assert!(
            game.find(A, if cast { Graveyard } else { Exile }, QUILL)
                .is_some()
        );
    }
}
#[test]
fn all_lands_and_unsupported_restrictions_do_not_offer_a_spell() {
    let s = dig(false);
    assert!(s.st.zones.libraries[0].is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for bad in [
        TOME.replace("DungeonsCompleted$Amount", "DungeonsCompleted$Other"),
        TOME.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        TOME.replace("Optional$ True", "Optional$ False"),
        TOME.replace("Initiative.2.1", "Initiative.2.X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
