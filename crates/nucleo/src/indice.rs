//! El índice que traen algunos documentos: sus marcadores, cuáles están a la vista y en cuál se está
//! leyendo. No sabe nada de ventanas.

/// A dónde lleva un marcador. No hay más: ni direcciones, ni archivos, ni acciones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meta {
    pub pagina: usize,
    pub hoja: (f32, f32),
    /// En puntos desde el borde de arriba, si lo dice.
    pub arriba: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marcador {
    pub titulo: String,
    /// Cero, los de más afuera.
    pub nivel: usize,
    /// Si quien hizo el documento quiso que se vea lo que tiene adentro.
    pub abierto: bool,
    pub meta: Option<Meta>,
}

/// Ningún título útil es más largo.
const TITULO: usize = 240;

/// Un título en un solo renglón, sin los signos que no se ven o dan vuelta el texto.
pub(crate) fn limpiar(titulo: &str) -> String {
    let visible = |c: &char| {
        !matches!(c, '\u{AD}' | '\u{61C}' | '\u{200B}' | '\u{200E}' | '\u{200F}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    let junto = |c: char| if c.is_control() { ' ' } else { c };
    let limpio: String = titulo.chars().filter(visible).map(junto).collect();
    let limpio = limpio.split_whitespace().collect::<Vec<_>>().join(" ");
    match limpio.char_indices().nth(TITULO) {
        Some((fin, _)) => format!("{}…", limpio[..fin].trim_end()),
        None => limpio,
    }
}

#[derive(Default)]
pub struct Indice {
    /// Cada uno seguido por los que tiene adentro.
    todos: Vec<Marcador>,
    /// En el orden en que se leen: página, altura y cuál es.
    leidos: Vec<(usize, f32, usize)>,
}

impl Indice {
    pub fn nuevo(mut todos: Vec<Marcador>) -> Self {
        // Uno solo que envuelve a los demás no dice nada si está cerrado.
        if todos.iter().filter(|m| m.nivel == 0).count() == 1 {
            todos[0].abierto = true;
        }
        let lugar = |(i, m): (usize, &Marcador)| {
            m.meta.map(|t| (t.pagina, t.arriba.filter(|y| y.is_finite()).unwrap_or(0.0), i))
        };
        let mut leidos: Vec<_> = todos.iter().enumerate().filter_map(lugar).collect();
        leidos.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        Self { todos, leidos }
    }

    pub fn vacio(&self) -> bool {
        self.todos.is_empty()
    }

    /// Si dicen lo mismo, sin mirar cuáles están abiertos.
    pub fn es_igual(&self, otro: &Self) -> bool {
        let igual = |(a, b): (&Marcador, &Marcador)| {
            (&a.titulo, a.nivel, a.meta) == (&b.titulo, b.nivel, b.meta)
        };
        self.todos.len() == otro.todos.len() && self.todos.iter().zip(&otro.todos).all(igual)
    }

    /// Si alguno tiene otros adentro.
    pub fn hay_adentro(&self) -> bool {
        self.todos.iter().any(|m| m.nivel > 0)
    }

    pub fn marcador(&self, i: usize) -> Option<&Marcador> {
        self.todos.get(i)
    }

    pub fn tiene_adentro(&self, i: usize) -> bool {
        self.todos.get(i + 1).is_some_and(|m| m.nivel > self.todos[i].nivel)
    }

    /// Los que no están adentro de uno cerrado.
    pub fn a_la_vista(&self) -> Vec<usize> {
        let mut v = vec![];
        let mut cerrado = usize::MAX;
        for (i, m) in self.todos.iter().enumerate() {
            if m.nivel <= cerrado {
                cerrado = if m.abierto { usize::MAX } else { m.nivel };
                v.push(i);
            }
        }
        v
    }

    /// Abre o cierra uno. Devuelve si cambió algo.
    pub fn abrir(&mut self, i: usize, si: bool) -> bool {
        if i >= self.todos.len() || !self.tiene_adentro(i) || self.todos[i].abierto == si {
            return false;
        }
        self.todos[i].abierto = si;
        true
    }

    /// El que lo contiene.
    pub fn padre(&self, i: usize) -> Option<usize> {
        let nivel = self.todos.get(i)?.nivel;
        (0..i).rev().find(|&p| self.todos[p].nivel < nivel)
    }

    /// El mismo o, si está adentro de uno cerrado, el de más afuera que lo esté.
    pub fn el_que_se_ve(&self, i: usize) -> usize {
        let (mut visto, mut p) = (i, i);
        while let Some(q) = self.padre(p) {
            if !self.todos[q].abierto {
                visto = q;
            }
            p = q;
        }
        visto
    }

    /// En qué parte se está leyendo: la última que empieza en ese lugar o antes.
    pub fn en(&self, pagina: usize, y: f32) -> Option<usize> {
        // Las medidas del documento se redondean.
        let antes = |l: &(usize, f32, usize)| l.0 < pagina || l.0 == pagina && l.1 <= y + 0.5;
        let n = self.leidos.partition_point(antes);
        Some(self.leidos[n.checked_sub(1)?].2)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn m(titulo: &str, nivel: usize, abierto: bool, pagina: usize, y: f32) -> Marcador {
        let meta = Some(Meta { pagina, hoja: (600.0, 800.0), arriba: Some(y) });
        Marcador { titulo: titulo.into(), nivel, abierto, meta }
    }

    fn libro() -> Indice {
        Indice::nuevo(vec![
            m("1", 0, true, 0, 0.0),
            m("1.1", 1, false, 0, 300.0),
            m("1.1.1", 2, false, 1, 0.0),
            m("1.2", 1, false, 2, 50.0),
            m("2", 0, false, 3, 0.0),
            m("2.1", 1, true, 3, 0.0),
            m("2.1.1", 2, true, 4, 100.0),
            m("3", 0, true, 9, 0.0),
        ])
    }

    #[test]
    fn se_abre_y_se_cierra() {
        let mut i = libro();
        assert_eq!(i.a_la_vista(), [0, 1, 3, 4, 7]);
        // Lo que estaba abierto adentro sigue abierto.
        assert!(i.abrir(4, true) && !i.abrir(4, true));
        assert_eq!(i.a_la_vista(), [0, 1, 3, 4, 5, 6, 7]);
        assert!(i.abrir(0, false));
        assert_eq!(i.a_la_vista(), [0, 4, 5, 6, 7]);
        assert!(!i.abrir(7, false) && !i.abrir(99, true));
        assert_eq!(
            [i.padre(6), i.padre(2), i.padre(7), i.padre(99)],
            [Some(5), Some(1), None, None]
        );
        assert_eq!([i.el_que_se_ve(2), i.el_que_se_ve(6), i.el_que_se_ve(7)], [0, 6, 7]);
    }

    #[test]
    fn dice_en_que_parte_se_lee() {
        let i = libro();
        let en = |p, y| i.en(p, y).map(|n| i.marcador(n).unwrap().titulo.as_str());
        assert_eq!(en(0, 0.0), Some("1"));
        assert_eq!(en(0, 299.0), Some("1"));
        assert_eq!(en(0, 299.8), Some("1.1"));
        assert_eq!(en(2, 0.0), Some("1.1.1"));
        // Si dos empiezan en el mismo lugar, el de más adentro.
        assert_eq!(en(3, 0.0), Some("2.1"));
        assert_eq!(en(8, 0.0), Some("2.1.1"));
        assert_eq!(en(500, 0.0), Some("3"));
        // Antes del primero no hay ninguno, y el orden del índice puede no ser el de las hojas.
        let i = Indice::nuevo(vec![m("b", 0, false, 5, 0.0), m("a", 0, false, 2, 0.0)]);
        assert_eq!([i.en(1, 0.0), i.en(3, 0.0), i.en(5, 0.0)], [None, Some(1), Some(0)]);
        assert_eq!(Indice::default().en(0, 0.0), None);
    }

    #[test]
    fn uno_solo_que_envuelve_a_todos_se_abre() {
        let i = Indice::nuevo(vec![m("libro", 0, false, 0, 0.0), m("1", 1, false, 0, 0.0)]);
        assert_eq!(i.a_la_vista(), [0, 1]);
    }

    #[test]
    fn los_titulos_quedan_limpios() {
        assert_eq!(limpiar("  Uno\r\n\tdos\u{202E} tres\u{0}"), "Uno dos tres");
        assert_eq!(limpiar("\u{200B}\n"), "");
        let largo = limpiar(&"ñ".repeat(500));
        assert_eq!((largo.chars().count(), largo.ends_with('…')), (TITULO + 1, true));
    }
}
