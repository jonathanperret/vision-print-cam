//! What the two commentators say. Two lines of at most 43 letters; `{}` stands for a driver's name.
use crate::race::Event;
use crate::world::obj;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Gege,
    Monique,
}
use Who::*;
pub type Say = (Who, &'static str);

pub static START: &[Say] = &[
    (Gege, "Et c'est parti ! Enfin,\ncertains sont partis."),
    (Monique, "Départ impeccable, si on\nregarde ailleurs."),
    (Gege, "Ils sont tous partis dans le même sens,\nc'est déjà un progrès !"),
];
pub static CHAT: &[Say] = &[
    (Gege, "Monique, tu as pensé\nà fermer le gaz ?"),
    (Monique, "Je n'ai rien compris à cette course,\nmais j'adore les couleurs."),
    (Gege, "À ce rythme, on aura fini\navant le fromage."),
    (Monique, "Un message personnel : le propriétaire\nde la benne est mal garé."),
    (Gege, "C'est beau, le sport.\nSurtout assis."),
    (Monique, "Notre partenaire du jour : les gants\nMoufle, les gants qui moufflent."),
    (Gege, "Je rappelle que le premier gagne\nun jambon. Le dernier aussi."),
    (Monique, "On me signale un pilote qui roule\navec le frein à main. Bravo."),
    (Gege, "Dans ma jeunesse, on faisait ça\nà reculons et sous la pluie."),
    (Monique, "Le public est debout ! Ah non,\nil s'en va."),
];
static SOLID: &[Say] = &[
    (Monique, "Aïe. Le décor était là\navant, pourtant."),
    (Gege, "Il a freiné avec les dents !"),
    (Monique, "Ça, c'est le pare-chocs.\nEt ça, c'était le pare-chocs."),
    (Gege, "Bien visé !"),
];
static TREE: &[Say] = &[
    (Gege, "L'arbre n'a pas bougé.\nUn professionnel."),
    (Monique, "Un arbre a surgi, dira-t-il\nà son assureur."),
    (Gege, "Tiens, il s'est arrêté\npour regarder les feuilles."),
];
static HOUSE: &[Say] = &[(Monique, "On frappe, avant d'entrer !"), (Gege, "Il a trouvé la cuisine.\nIl reste des crêpes ?")];
static CACTUS: &[Say] = &[(Gege, "Ça pique !"), (Monique, "Un cactus. Il va mettre\nla soirée à les enlever.")];
static COW: &[Say] = &[
    (Gege, "La vache ! Non, vraiment :\nla vache."),
    (Monique, "Elle vole ! Je l'ai toujours su."),
    (Gege, "Le lait sera fouetté, ce soir."),
];
static SNOWMAN: &[Say] = &[(Monique, "Il était trois jours de travail\npour les enfants du village !"), (Gege, "La carotte est sauve,\nc'est l'essentiel.")];
static ALIEN: &[Say] = &[(Gege, "Premier contact avec\nune autre civilisation : réussi."), (Monique, "Il venait en paix, celui-là.")];
static CRATE: &[Say] = &[(Monique, "C'était marqué « fragile »."), (Gege, "Mes assiettes !")];
static BUOY: &[Say] = &[(Gege, "Et une bouée de moins !"), (Monique, "Les bouées, on passe entre.\nEntre.")];
static BUMP: &[Say] = &[
    (Monique, "{} n'a pas aimé,\nmais alors pas du tout."),
    (Gege, "Un petit bisou à {} !"),
    (Monique, "Constat à l'amiable avec {} ?\nPas très à l'amiable."),
];
static FLIGHT: &[Say] = &[
    (Gege, "Mesdames et messieurs, veuillez\nattacher vos ceintures."),
    (Monique, "Il a eu le temps de lire\nle journal, là-haut."),
    (Gege, "L'atterrissage est noté...\ndeux sur vingt."),
];
static SPLASH: &[Say] = &[(Monique, "Plouf. Le permis bateau,\nc'est au guichet trois."), (Gege, "Il voulait la laver, sans doute.")];
static LAP: &[Say] = &[(Gege, "Un tour de fait ! Il paraît\nque les autres sont pareils."), (Monique, "Dernier tour ! C'est maintenant\nqu'on arrête de bricoler.")];
static OVERTOOK: &[Say] = &[
    (Gege, "{} se fait doubler !\nÇa va jaser au village."),
    (Monique, "Au revoir {},\non t'écrira."),
    (Gege, "Et hop, {} derrière !"),
];
static OVERTAKEN: &[Say] = &[
    (Monique, "{} passe devant,\nen faisant coucou."),
    (Gege, "Doublé par {} !\nMa grand-mère a ri."),
    (Monique, "{} avait un rendez-vous,\napparemment."),
];
static RESCUED: &[Say] = &[(Gege, "La dépanneuse vous remercie\nde votre fidélité."), (Monique, "Et voilà, remis sur la route.\nC'est la route, là. Tout droit.")];
pub static WRONG: &[Say] = &[(Monique, "C'est l'autre sens.\nL'AUTRE sens."), (Gege, "Il a oublié quelque chose\nà la maison.")];
pub static WON: &[Say] = &[(Gege, "PREMIER ! Je n'y croyais pas,\net j'avais raison de douter."), (Monique, "Victoire ! Le jambon\nest à vous.")];
pub static MIDDLE: &[Say] = &[(Monique, "Ni premier ni dernier :\nla vraie élégance."), (Gege, "Une belle place\nde milieu de tableau. Au milieu.")];
pub static LAST: &[Say] = &[(Gege, "Dernier ! Mais\nquel panache dans la lenteur."), (Monique, "On rallume les lumières,\nle dernier est arrivé.")];
pub static ALONE: &[Say] = &[(Monique, "Premier sur un.\nQuel suspense."), (Gege, "Le chrono est formel :\nc'était un temps.")];

/// What can be said of an event, and whether it cannot wait.
pub fn about(e: Event, last_lap: bool) -> (&'static [Say], bool) {
    match e {
        Event::Crash(_, 0) => (&[], false),
        Event::Crash(obj::TREE | obj::FIR | obj::PALM, _) => (TREE, false),
        Event::Crash(obj::HOUSE, _) => (HOUSE, true),
        Event::Crash(obj::CACTUS, _) => (CACTUS, false),
        Event::Crash(..) => (SOLID, false),
        Event::Knocked(obj::COW) => (COW, true),
        Event::Knocked(obj::SNOWMAN) => (SNOWMAN, true),
        Event::Knocked(obj::ALIEN) => (ALIEN, true),
        Event::Knocked(obj::CRATE) => (CRATE, false),
        Event::Knocked(obj::BUOY) => (BUOY, false),
        Event::Knocked(_) => (&[], false),
        Event::Bump(_) => (BUMP, false),
        Event::Landed(n) if n > 70 => (FLIGHT, false),
        Event::Landed(_) => (&[], false),
        Event::Splash => (SPLASH, true),
        Event::Lap(_) => (if last_lap { &LAP[1..] } else { &LAP[..1] }, true),
        Event::Finished => (&[], false), // depends on the place: the game sees to it
        Event::Overtook(_) => (OVERTOOK, false),
        Event::Overtaken(_) => (OVERTAKEN, false),
        Event::Rescued => (RESCUED, true),
    }
}
/// Everything there is, for the test that it fits.
pub fn all() -> impl Iterator<Item = &'static Say> {
    [START, CHAT, SOLID, TREE, HOUSE, CACTUS, COW, SNOWMAN, ALIEN, CRATE, BUOY, BUMP, FLIGHT, SPLASH, LAP, OVERTOOK, OVERTAKEN, RESCUED, WRONG, WON, MIDDLE, LAST, ALONE].into_iter().flatten()
}
