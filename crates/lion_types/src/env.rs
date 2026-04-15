use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ScopeStack<T> {
    scopes: Vec<HashMap<String, T>>,
}

impl<T> Default for ScopeStack<T> {
    fn default() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }
}

impl<T: Clone> ScopeStack<T> {
    pub fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = (String, T)>,
    {
        let mut stack = Self::default();
        stack.scopes[0].extend(iter);
        stack
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub fn insert(&mut self, name: String, value: T) {
        self.scopes
            .last_mut()
            .expect("scope stack should always have a root scope")
            .insert(name, value);
    }

    pub fn assign(&mut self, name: &str, value: T) -> bool {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                *slot = value;
                return true;
            }
        }
        false
    }

    pub fn get(&self, name: &str) -> Option<&T> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }
}

#[derive(Debug, Clone)]
pub struct ScopedSet {
    scopes: Vec<HashSet<String>>,
}

impl Default for ScopedSet {
    fn default() -> Self {
        Self {
            scopes: vec![HashSet::new()],
        }
    }
}

impl ScopedSet {
    pub fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = String>,
    {
        Self {
            scopes: vec![iter.into_iter().collect()],
        }
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(HashSet::new());
    }

    pub fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub fn insert(&mut self, value: String) {
        self.scopes
            .last_mut()
            .expect("scoped set should always have a root scope")
            .insert(value);
    }

    pub fn contains(&self, value: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(value))
    }
}
