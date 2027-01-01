//! D-1584. See docs/rules-notes/d1584-combined-creature.md.
use card_model::{CardType, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SPELL: &str = "Test Wandering Choir";
const CHOIR: &str = "Name:Test Wandering Choir\nManaCost:0\nTypes:Creature Spirit\nPT:1/2\n\
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.\n\
SVar:Pick:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Gather | SubAbility$ Copy\n\
SVar:Gather:DB$ ChooseCard | Choices$ Creature.RememberedPlayerCtrl | Mandatory$ True | Amount$ 1 | ChoiceTitle$ Choose a creature | ImprintChosen$ True\n\
SVar:Copy:DB$ CopyPermanent | Choices$ Creature.IsImprinted | ChoiceTitle$ Choose one | SetPower$ Imprinted$CardPower | SetToughness$ Imprinted$CardToughness | SetColor$ Colorless | AddTypes$ Creature & Otter | RemoveCardTypes$ True | RemoveSubTypes$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearChosenCard$ True | ClearImprinted$ True\nOracle:Text.";
const GRACE: &str = "Name:Test Snow Hare\nManaCost:1 U\nTypes:Snow Artifact Creature Shapeshifter\nPT:2/2\nK:Changeling\nK:Hexproof\nOracle:Changeling, hexproof";
const CRAB: &str = "Name:Test Tidal Crab\nManaCost:1 U\nTypes:Creature Crab\nPT:3/4\nOracle:";
const WEAKEN: &str = "Name:Test Limp\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -7 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test New Reflection\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Tidal Dismissal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[CHOIR, GRACE, CRAB, WEAKEN, COPY, KILL], &[]),
        1584,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            SPELL,
            "Test New Reflection",
            "Test Limp",
            "Test Tidal Dismissal",
        ],
    );
    sc.card(A, Battlefield, "Test Tidal Crab");
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn pick(s: &mut Script, id: ObjectId) {
    assert_eq!(s.who(), A);
    s.pick("creature", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn the_caster_chooses_each_creature_and_the_model_and_later_copies_keep_the_exceptions() {
    let mut sc = setup();
    let hare = sc.card(B, Battlefield, "Test Snow Hare");
    sc.card(B, Battlefield, "Test Tidal Crab");
    let crab = sc.card(C, Battlefield, "Test Tidal Crab");
    sc.counters(crab, CounterKind::PlusOne, 1);
    sc.card(C, Battlefield, "Test Snow Hare");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("for each opponent")
            && text.contains("colorless Otter creature")
            && text.contains("total toughness"),
        "{text}"
    );
    s.cast(SPELL)
        .cast("Test Limp")
        .target_object(crab)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    pick(&mut s, hare);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        assert_eq!(g.kind(), ChoiceKind::ChooseCards);
        assert_eq!(g.options().len(), 2);
        pick(g, crab);
        assert_eq!(g.kind(), ChoiceKind::ChooseCopyModel);
        assert_eq!(
            g.options(),
            &[
                OptionDesc::Card { card: hare },
                OptionDesc::Card { card: crab }
            ]
        );
        pick(g, hare);
        let ids = tokens(g);
        assert_eq!(ids.len(), 1);
        assert_eq!(g.st.stack.len(), 1);
        g.cast("Test Tidal Dismissal")
            .target_object(crab)
            .pass_all();
        g.cast("Test New Reflection")
            .target_object(ids[0])
            .pass_all();
        let ids = tokens(g);
        assert_eq!(ids.len(), 2);
        for id in ids {
            let c = chars(&g.st, id);
            assert_eq!(c.name, "Test Snow Hare");
            assert_eq!(c.controller, A);
            assert_eq!(c.mana_value(), 2);
            assert!(c.supertypes.contains(&Supertype::Snow));
            assert!(c.colors.is_empty());
            assert_eq!(c.card_types, [CardType::Creature]);
            assert!(c.has_subtype("Otter") && !c.has_subtype("Shapeshifter"));
            assert!(c.has(Keyword::Hexproof) && !c.has(Keyword::Changeling));
            assert_eq!((c.power, c.toughness), (Some(-1), Some(7)));
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn skip_empty_opponents_and_do_nothing_without_a_model() {
    for remains in [true, false] {
        let mut sc = setup();
        let crab = sc.card(B, Battlefield, "Test Tidal Crab");
        let mut s = Script::new(sc.build());
        s.cast(SPELL);
        if !remains {
            s.cast("Test Tidal Dismissal")
                .target_object(crab)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(tokens(&s).len(), usize::from(remains));
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Battlefield, SPELL).is_some());
    }
}
#[test]
fn reject_altered_choosers_exceptions_or_memory() {
    for bad in [
        CHOIR.replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        CHOIR.replace("Mandatory$ True", "Mandatory$ False"),
        CHOIR.replace("Imprinted$CardPower", "Imprinted$CardToughness"),
        CHOIR.replace("Creature & Otter", "Creature & Invalid"),
        CHOIR.replace("RemoveCardTypes$ True", "RemoveCardTypes$ False"),
        CHOIR.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        CHOIR.replace("Amount$ 1", "Amount$ 2"),
        CHOIR.replace("DB$ CopyPermanent", "DB$ CopyPermanent | NumCopies$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
