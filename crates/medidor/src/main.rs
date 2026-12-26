//! Mide cuánto tarda cualquier lector en mostrar un PDF que ya se puede leer, visto desde afuera.
//!
//! No usa nada de lo que informe el lector: lo lanza, mira la pantalla y anota el primer cuadro en
//! el que el patrón de la página es legible. Todos pasan por la misma vara.

#[cfg(windows)]
mod equipo;
#[cfg(windows)]
mod lectores;
#[cfg(windows)]
mod medir;
#[cfg(windows)]
mod pantalla;
#[cfg(windows)]
mod parpadeo;
#[cfg(windows)]
mod proceso;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let resultado = medir::ejecutar(&args);
    if let Err(e) = &resultado {
        eprintln!("\nError: {e}");
    }
    // Con doble clic, la consola se cerraría sin dejar leer el resultado.
    if args.is_empty() {
        println!("\nEnter para cerrar.");
        _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(resultado.is_err() as i32);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("El medidor funciona en Windows.");
}
