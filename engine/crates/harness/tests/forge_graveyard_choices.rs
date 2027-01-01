//! D-741. See docs/rules-notes/d741-graveyard-choices.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    layers::{chars, controller_of},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Crossroads";
const CROSS: &str = "Name:Test Crossroads\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Mill | NumCards$ 2 | Defined$ Player | SubAbility$ Each | SpellDescription$ Text.\n\
 SVar:Each:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Pick | SubAbility$ Rise\n\
 SVar:Pick:DB$ ChooseCard | Defined$ You | Choices$ Creature.RememberedPlayerCtrl,Planeswalker.RememberedPlayerCtrl | ChoiceZone$ Graveyard | Mandatory$ True | Amount$ 1 | ChoiceTitle$ Pick one. | ImprintChosen$ True\n\
 SVar:Rise:DB$ ChangeZone | Defined$ Imprinted | GainControl$ True | Origin$ Graveyard | Destination$ Battlefield | SubAbility$ Clan | StackDescription$ None\n\
 SVar:Clan:DB$ AnimateAll | ValidCards$ Creature.YouCtrl | Types$ Phyrexian | Duration$ Permanent | SubAbility$ Finish\n\
 SVar:Finish:DB$ Cleanup | ClearChosenCard$ True | ClearImprinted$ True\n\
 Oracle:Each player mills two cards. For each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control. Then each creature you control becomes a Phyrexian in addition to its other types.";
const MOUSE: &str = "Name:Test Stone Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Stone Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever another creature you control enters, you gain 2 life.";
const PW: &str = "Name:Test Stone Captain\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Test Stone Mouse";
const DOG: &str = "Test Stone Fox";
const HERO: &str = "Test Stone Captain";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CROSS, MOUSE, FOX, PW], &[]),
        741,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, CAT]);
    sc
}
#[test]
fn choose_in_every_graveyard_before_any_entrance_then_update_your_creatures() {
    let mut sc = scene();
    let old = sc.card(A, Graveyard, CAT);
    sc.cards(A, Library, &["Forest", HERO, "Plains"]);
    sc.cards(B, Library, &["Forest", DOG, HERO]);
    sc.card(B, Graveyard, "Mountain");
    sc.card(C, Graveyard, HERO);
    sc.card(C, Library, "Swamp");
    let mine = sc.card(A, Battlefield, CAT);
    let theirs = sc.card(B, Battlefield, CAT);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("each player mills two cards")
            || text.contains("Each player mills two cards"),
        "{text}"
    );
    assert!(
        text.contains("in that player's graveyard") && text.contains("Phyrexian"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    for p in [A, B] {
        assert_eq!(s.who(), p);
        assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, C).decision.is_none());
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick("old", |_, o| *o == OptionDesc::Card { card: old });
    assert!(s.st.still_there(old));
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: B,
            zone: Graveyard
        }
    );
    assert_eq!(s.who(), A);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    let start = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "new",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==DOG),
        );
        assert!(g.find(A, Graveyard, HERO).is_some() && g.find(B, Graveyard, HERO).is_some());
        let fox = g.find(B, Battlefield, DOG).unwrap();
        let hero = g.find(C, Battlefield, HERO).unwrap();
        assert_eq!(controller_of(&g.st, fox), A);
        assert_eq!(controller_of(&g.st, hero), A);
        assert_eq!(g.st.object(hero).counters_of(CounterKind::LOYALTY), 4);
        assert!(chars(&g.st, fox).has_subtype("Fox") && chars(&g.st, fox).has_subtype("Phyrexian"));
        assert!(chars(&g.st, mine).has_subtype("Phyrexian"));
        assert!(!chars(&g.st, theirs).has_subtype("Phyrexian"));
        assert!(!chars(&g.st, hero).has_subtype("Phyrexian"));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
        g.cast(CAT).pass_all().pass_all();
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| chars(&g.st, id).has_subtype("Phyrexian"))
                .count(),
            3
        );
    }
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn skip_empty_and_unmatched_zones_but_still_affect_your_existing_creatures() {
    let mut sc = scene();
    let ours = sc.card(A, Battlefield, CAT);
    sc.card(B, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(chars(&s.st, ours).has_subtype("Phyrexian"));
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert!(s.st.result.is_none());
}
#[test]
fn require_a_complete_common_move_and_exact_chooser() {
    for bad in [
        CROSS.replace("Mandatory$ True", "Mandatory$ False"),
        CROSS.replace("Defined$ You", "Defined$ RememberedPlayer"),
        CROSS.replace("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        CROSS.replace(" | GainControl$ True", ""),
        CROSS.replace("Types$ Phyrexian", "Types$ Island"),
        CROSS.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
