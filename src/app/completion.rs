//! The composer's paths, completed with Tab.

use super::*;

/// Replace the token being completed with the current candidate (or the
/// longest common prefix when the candidates were just fetched).
pub fn apply_completion(c: &mut Composer) {
    if c.cands.is_empty() {
        return;
    }
    let pick = if c.cands.len() == 1 {
        c.cands[0].clone()
    } else if c.cand_idx >= c.cands.len() {
        // First Tab: extend to the longest common prefix, show the candidates.
        let first = &c.cands[0];
        let mut n = first.len();
        for o in &c.cands[1..] {
            n = n.min(first.chars().zip(o.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum());
        }
        first[..n].to_string()
    } else {
        c.cands[c.cand_idx].clone()
    };
    let start = c.token_start.min(c.text.len());
    c.text.truncate(start);
    c.text.push_str(&pick);
    if c.cands.len() == 1 && !pick.ends_with('/') {
        c.text.push(' ');
        c.cands.clear();
    } else if c.cands.len() == 1 {
        // Descend into the directory on the next Tab.
        c.cands.clear();
    }
}

impl App {
    /// Start path completion for the composer of `pane_id` (Tab).
    pub fn start_completion(&mut self, pane_id: usize) {
        let Some(p) = self.model.panes.get(&pane_id) else { return };
        let host = p.host.clone();
        let cwd = p.term.cwd.clone().or(p.initial_cwd.clone());
        let home = self.model.conns.get(&host).and_then(|c| c.home());
        let Some(c) = self.model.panes.get_mut(&pane_id).and_then(|p| p.composer.as_mut()) else { return };
        if !c.cands.is_empty() {
            // Cycle through the current candidates.
            c.cand_idx = if c.cand_idx >= c.cands.len() { 0 } else { (c.cand_idx + 1) % c.cands.len() };
            apply_completion(c);
            return;
        }
        let start = c.text.rfind([' ', '\t', '\n', '=', '"', '\'']).map(|i| i + 1).unwrap_or(0);
        let token = c.text[start..].to_string();
        let (dir_part, prefix) = match token.rfind('/') {
            Some(i) => (token[..=i].to_string(), token[i + 1..].to_string()),
            None => (String::new(), token.clone()),
        };
        let resolved = if dir_part.starts_with('/') || (dir_part.len() > 1 && dir_part.as_bytes()[1] == b':') {
            dir_part.clone()
        } else if let Some(rest) = dir_part.strip_prefix("~/") {
            join(&home.clone().unwrap_or_default(), rest)
        } else {
            let base = cwd.or(home).unwrap_or_else(|| ".".into());
            if dir_part.is_empty() {
                base
            } else {
                join(&base, &dir_part)
            }
        };
        c.token_start = start + dir_part.len();
        c.token_dir = resolved.clone();
        c.pending = true;
        let _ = prefix;
        // Prefer the local cache of the remote directory: no round trip at all.
        let key = (host.clone(), resolved.trim_end_matches('/').to_string());
        let key = if key.1.is_empty() { (host.clone(), "/".to_string()) } else { key };
        if let Some(l) = self.model.files.listed.get(&key).filter(|l| l.at.elapsed() < Duration::from_secs(15)) {
            let names: Vec<String> = l.entries.iter().map(|e| if e.dir { format!("{}/", e.name) } else { e.name.clone() }).collect();
            let c = self.model.panes.get_mut(&pane_id).and_then(|p| p.composer.as_mut()).unwrap();
            let pre = c.text[c.token_start..].to_string();
            c.cands = names.into_iter().filter(|n| n.starts_with(&pre)).collect();
            c.cand_idx = usize::MAX;
            c.pending = false;
            apply_completion(c);
            return;
        }
        let pre = {
            let c = self.model.panes.get_mut(&pane_id).and_then(|p| p.composer.as_mut()).unwrap();
            c.text[c.token_start..].to_string()
        };
        self.request(&host, Op::Complete { dir: key.1.clone(), prefix: pre }, Pending::Complete { pane: pane_id });
    }
}
