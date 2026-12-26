//! Parser de Valve Data Format (`.vdf` / `.acf`): pares clave-valor anidados.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Steam no es consistente con las mayusculas de las claves entre versiones.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => {
                entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
            }
            Value::Text(_) => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Text(s) => Some(s),
            Value::Object(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Object(entries) => entries,
            Value::Text(_) => &[],
        }
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut it = input.trim_start_matches('\u{feff}').chars().peekable();

    while let Some(c) = it.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => s.extend(it.next()),
                        _ => s.push(c),
                    }
                }
                out.push(Token::Text(s));
            }
            '/' if it.peek() == Some(&'/') => {
                while it.next_if(|c| *c != '\n').is_some() {}
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = String::from(c);
                while let Some(c) = it.next_if(|c| !c.is_whitespace() && !matches!(c, '"' | '{' | '}')) {
                    s.push(c);
                }
                out.push(Token::Text(s));
            }
        }
    }
    out
}

/// Nunca falla: un archivo truncado devuelve lo que se pudo leer.
pub fn parse(input: &str) -> Value {
    let mut stack: Vec<(String, Vec<(String, Value)>)> = vec![(String::new(), Vec::new())];
    let mut key: Option<String> = None;

    for token in tokenize(input) {
        match token {
            Token::Text(s) => match key.take() {
                Some(k) => stack.last_mut().unwrap().1.push((k, Value::Text(s))),
                None => key = Some(s),
            },
            Token::Open => stack.push((key.take().unwrap_or_default(), Vec::new())),
            Token::Close => {
                key = None;
                close(&mut stack);
            }
        }
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    Value::Object(stack.pop().unwrap().1)
}

fn close(stack: &mut Vec<(String, Vec<(String, Value)>)>) {
    if stack.len() > 1 {
        let (name, entries) = stack.pop().unwrap();
        stack.last_mut().unwrap().1.push((name, Value::Object(entries)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifiesto_de_steam() {
        let v = parse(
            "\"AppState\"\n{\n\t\"appid\"\t\t\"105600\"\n\t\"name\"\t\t\"Terraria\"\n\t\"UserConfig\"\n\t{\n\t\t\"language\"\t\t\"spanish\"\n\t}\n\t\"installdir\"\t\t\"Terraria\"\n}\n",
        );
        let app = v.get("appstate").unwrap();
        assert_eq!(app.text("AppID"), Some("105600"));
        assert_eq!(app.text("installdir"), Some("Terraria"));
        assert_eq!(app.get("UserConfig").unwrap().text("language"), Some("spanish"));
    }

    #[test]
    fn escapes_comentarios_y_llaves_en_linea() {
        let v = parse("// nota\n\"libraryfolders\" { \"0\" { \"path\" \"D:\\\\SteamLibrary\" } } // fin");
        let lib = v.get("libraryfolders").unwrap().get("0").unwrap();
        assert_eq!(lib.text("path"), Some(r"D:\SteamLibrary"));
    }

    #[test]
    fn archivo_truncado_o_basura_no_rompe() {
        let v = parse("\"AppState\" { \"name\" \"Med");
        assert_eq!(v.get("AppState").unwrap().text("name"), Some("Med"));
        parse("}}}{{\"");
        parse("");
    }
}
