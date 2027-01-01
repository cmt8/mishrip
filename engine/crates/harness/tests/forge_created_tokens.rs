//! "Activate only if you created a token this turn" (D-113 part 4, Forge `tokenCreated`): a
//! token an effect created this turn (CR 111.1–111.2), not a copy of a permanent spell that
//! became a token (608.3f); and "activate only if [a count] …" as a restriction on activating
//! (CR 602.5). Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d113-created-tokens.md.

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 1] = [(
    "w_1_1_test_spirit",
    "Name:Test Spirit Token\nManaCost:no cost\nTypes:Creature Spirit\nPT:1/1\nOracle:Text.",
)];

const IDOL: &str = "Name:Test Token Idol\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Draw | Cost$ T | NumCards$ 1 | CheckSVar$ X | SpellDescription$ Draw a card. Activate only if you created a token this turn.\n\
    SVar:X:Count$ThisTurnEntered_Battlefield_Card.tokenCreated+YouOwn\n\
    Oracle:{T}: Draw a card. Activate only if you created a token this turn.";

const CONJURE: &str = "Name:Test Conjure Spirit\nManaCost:W\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ w_1_1_test_spirit | TokenOwner$ You | SpellDescription$ Text.\n\
    Oracle:Create a 1/1 white Spirit creature token.";

const BANISH: &str = "Name:Test Banish Spirit\nManaCost:W\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | TgtPrompt$ Text | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\n\
    Oracle:Exile target creature.";

const MIRROR: &str = "Name:Test Spell Mirror\nManaCost:U\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\n\
    Oracle:Copy target creature spell you control.";

const BEAR: &str = "Name:Test Mirror Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";

fn scenario(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[IDOL, CONJURE, BANISH, MIRROR, BEAR], &TOKENS),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn idol_offered(s: &Script) -> bool {
    s.has(|s, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if s.name(*source) == "Test Token Idol"))
}

fn settle(s: &mut Script) {
    for _ in 0..200 {
        if s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority && s.who() == P0 {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            let r = match &s.decision().prim {
                Primitive::PickN { min, .. } => Response::Pick((0..(*min).max(1)).collect()),
                Primitive::PickNumber { min, .. } => Response::Number(*min),
                Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
            };
            s.respond(r);
        }
    }
    panic!("never settled");
}

// CR 602.5, 111.2: not activatable until P0 has created a token this turn; then it is — and
// stays so after that token has left the battlefield (the turn's record, D-100).
#[test]
fn cr_602_5_activate_only_if_you_created_a_token_this_turn() {
    let mut sc = scenario(1);
    sc.card(P0, Zone::Battlefield, "Test Token Idol");
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Conjure Spirit", "Test Banish Spirit"],
    );
    let mut s = Script::new(sc.build());
    assert!(!idol_offered(&s), "no token created yet");
    s.cast("Test Conjure Spirit").pay();
    settle(&mut s);
    assert!(idol_offered(&s), "a token was created this turn");
    s.cast("Test Banish Spirit")
        .target("Test Spirit Token")
        .pay();
    settle(&mut s);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|&id| s.name(id) != "Test Spirit Token"),
        "the token is gone"
    );
    assert!(idol_offered(&s), "it was still created this turn");
}

// CR 608.3f, 111.13: a copy of a permanent spell becomes a token as it resolves but was not
// "created"; CR 111.2: an opponent's token isn't one you created.
#[test]
fn cr_608_3f_a_copied_spell_or_an_opponents_token_isnt_one_you_created() {
    let mut sc = scenario(2);
    sc.card(P0, Zone::Battlefield, "Test Token Idol");
    sc.cards(P0, Zone::Battlefield, &["Forest", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Mirror Bear", "Test Spell Mirror"]);
    sc.card(P1, Zone::Battlefield, "Plains");
    sc.card(P1, Zone::Hand, "Test Conjure Spirit");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Bear").pay();
    s.cast("Test Spell Mirror").target("Test Mirror Bear").pay();
    settle(&mut s);
    let bears: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Mirror Bear")
            .copied()
            .collect();
    assert_eq!(bears.len(), 2);
    assert!(bears.iter().any(|&id| s.st.object(id).is_token));
    assert!(
        !idol_offered(&s),
        "the copy became a token; it wasn't created"
    );
    // P1 creates one on P0's turn (an instant): still not P0's.
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Conjure Spirit").pay();
    settle(&mut s);
    assert!(!idol_offered(&s), "an opponent's token");
    let cat = forge_test_catalog(&[IDOL], &TOKENS);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Token Idol").unwrap()));
    assert!(
        text[0].starts_with("{T}: Draw a card. Activate only if"),
        "{text:?}"
    );
}
