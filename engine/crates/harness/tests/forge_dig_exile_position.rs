//! D-963. See docs/rules-notes/d963-dig-exile-position.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wharf Lantern";
const GIFT: &str = "Test Wharf Cart";
const MISS: &str = "Test Wharf Fog";
const LAMP: &str = "Name:Test Wharf Lantern\nManaCost:2\nTypes:Artifact Equipment\n\
 T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | Execute$ Look | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ X | ChangeNum$ 1 | Optional$ True | ChangeValid$ Card.nonLand | DestinationZone$ Exile | DestinationZone2$ Library | LibraryPosition$ -1 | RestRandomOrder$ True | RememberChanged$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Play | ValidZone$ Exile | Valid$ Card.IsRemembered | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:TriggerCount$DamageAmount\nOracle:Look at the cards. Put the others on the bottom in a random order.";
const BIRD: &str = "Name:Test Wharf Gull\nManaCost:1\nTypes:Creature Bird\nPT:3/2\nOracle:";
const CART: &str = "Name:Test Wharf Cart\nManaCost:W W W\nTypes:Artifact\nOracle:";
const FOG: &str = "Name:Test Wharf Fog\nManaCost:1\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene(top: &str) -> (Script, Vec<ObjectId>, engine_core::GameState) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAMP, BIRD, CART, FOG], &[]),
        963,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, NAME);
    let gull = sc.card(A, Battlefield, "Test Wharf Gull");
    sc.attach(id, gull);
    sc.card(A, Library, GIFT); // Below the three cards we get to see.
    let cards = sc.cards(A, Library, &["Forest", "Forest", top]);
    sc.turn(A, Step::BeginningOfCombat);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    for _ in 0..30 {
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![0]));
            }
            ChoiceKind::ChooseCards => break,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.st.player(B).life, 37);
    (s, cards, start)
}
#[test]
fn cr_608_2g_free_cast_in_combat_after_the_rest_have_gone_to_the_bottom() {
    let (mut s, cards, _) = scene(GIFT);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("random order")
            && text.contains("may exile a nonland card from among them. Put the rest")
            && text.contains("without paying"),
        "{text}"
    );
    assert_eq!(s.options(), [OptionDesc::Card { card: cards[2] }]);
    s.respond(Response::Pick(vec![0]));
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let exiled = s.find(A, Exile, GIFT).unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: exiled }]);
    assert!(
        s.st.zones.list(Library, A)[..2]
            .iter()
            .all(|id| cards[..2].contains(id))
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.name(g.st.stack[0].id), GIFT);
        g.pass_all();
        assert!(g.find(A, Battlefield, GIFT).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_401_4_no_match_and_decline_look_the_same_to_the_other_player() {
    let mut views = vec![];
    let mut streams = vec![];
    for top in [GIFT, "Forest"] {
        let (mut s, cards, start) = scene(top);
        views.push(player_view(&s.st, B));
        assert_eq!(s.options().len(), usize::from(top == GIFT));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(
            s.st.zones.list(Library, A)[..3]
                .iter()
                .all(|id| cards.contains(id))
        );
        assert!(s.find(A, Exile, GIFT).is_none());
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}

#[test]
fn cr_406_3_declining_the_offer_or_lacking_a_legal_target_leaves_the_card_in_exile() {
    for card in [GIFT, MISS] {
        let (mut s, _, _) = scene(card);
        s.respond(Response::Pick(vec![0]));
        if card == GIFT {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Exile, card).is_some());
        assert!(!s.can_cast(card) && !s.can_cast_with(card));
    }
}

#[test]
fn reject_unsupported_positions_and_modifiers() {
    for bad in ["0", "-2", "X", "-1 | Tapped$ True"] {
        assert!(
            !forge_test_blockers(&LAMP.replace("-1", bad)).is_empty(),
            "{bad}"
        );
    }
}
