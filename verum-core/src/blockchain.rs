use crate::block::Block;
use crate::transaction::Transaction;
use crate::consensus::PoAIConsensus;
use crate::wallet::Wallet;
use std::collections::{HashMap, HashSet};

/// Testnet musluğunun kaynağı. Yalnız yerel düğüm bu adresten imzasız gönderebilir.
pub const FOUNDATION_ADDRESS: &str = "VERUM_FOUNDATION";

pub struct Blockchain {
    pub chain: Vec<Block>,
    pub pending_transactions: Vec<Transaction>,
    consensus: PoAIConsensus,
}

impl Blockchain {
    pub fn new() -> Self {
        let genesis = Block::genesis();
        println!("🔵 VERUM Genesis Bloğu oluşturuldu");
        println!("   Hash: {}", genesis.hash);

        Blockchain {
            chain: vec![genesis],
            pending_transactions: Vec::new(),
            consensus: PoAIConsensus::new(),
        }
    }

    pub fn add_transaction(&mut self, tx: Transaction) -> bool {
        let authorised = tx.from == FOUNDATION_ADDRESS || Wallet::is_signed_by_sender(&tx);
        if !tx.is_valid() || !authorised || !self.can_spend(&tx) {
            println!("❌ Geçersiz işlem reddedildi: {}", tx.id);
            return false;
        }
        println!("📥 İşlem havuzuna eklendi: {} → {} ({} VRM)", tx.from, tx.to, tx.amount);
        self.pending_transactions.push(tx);
        true
    }

    /// Ağdan (bir eşten) gelen işlem: vakıf adresinden harcama kabul edilmez.
    pub fn add_network_transaction(&mut self, tx: Transaction) -> bool {
        tx.from != FOUNDATION_ADDRESS && self.add_transaction(tx)
    }

    /// Bakiye, bekleyen harcamalar düşüldükten sonra yetmeli; aynı işlem iki kez giremez.
    fn can_spend(&self, tx: &Transaction) -> bool {
        let known = self
            .chain
            .iter()
            .flat_map(|block| &block.transactions)
            .chain(&self.pending_transactions)
            .any(|other| other.id == tx.id);
        let pending: f64 = self
            .pending_transactions
            .iter()
            .filter(|other| other.from == tx.from)
            .map(|other| other.amount + other.fee)
            .sum();
        !known && self.get_balance(&tx.from) - pending >= tx.amount + tx.fee
    }

    /// Ağdan gelen blok: yalnız zincire eklenince zincir geçerli kalıyorsa alınır.
    pub fn accept_block(&mut self, block: Block) -> bool {
        let mut candidate = self.chain.clone();
        candidate.push(block);
        let accepted = Self::is_valid_chain(&candidate);
        if accepted {
            self.chain = candidate;
        }
        accepted
    }

    /// Ağdan gelen zincir: daha uzun ve geçerliyse benimsenir.
    pub fn replace_chain(&mut self, chain: Vec<Block>) -> bool {
        let accepted = chain.len() > self.chain.len() && Self::is_valid_chain(&chain);
        if accepted {
            self.chain = chain;
        }
        accepted
    }

    fn is_valid_chain(chain: &[Block]) -> bool {
        let genesis = Block::genesis();
        match chain.first() {
            Some(first) if first.hash == genesis.hash && first.has_valid_hashes() => {}
            _ => return false,
        }
        if chain.windows(2).any(|pair| {
            pair[1].header.previous_hash != pair[0].hash || !pair[1].has_valid_hashes()
        }) {
            return false;
        }

        let mut balances: HashMap<&str, f64> = HashMap::new();
        let mut seen = HashSet::new();
        for (index, block) in chain.iter().enumerate() {
            for tx in &block.transactions {
                if !seen.insert(tx.id.as_str()) {
                    return false;
                }
                if index > 0 {
                    let authorised =
                        tx.from == FOUNDATION_ADDRESS || Wallet::is_signed_by_sender(tx);
                    let available = balances.get(tx.from.as_str()).copied().unwrap_or(0.0);
                    if !tx.is_valid() || !authorised || available < tx.amount + tx.fee {
                        return false;
                    }
                    *balances.entry(tx.from.as_str()).or_default() -= tx.amount + tx.fee;
                }
                *balances.entry(tx.to.as_str()).or_default() += tx.amount;
            }
        }
        true
    }

    pub fn mine_pending_transactions(&mut self) -> Option<&Block> {
        if self.pending_transactions.is_empty() {
            println!("⚠️  İşlem havuzu boş.");
            return None;
        }

        let previous_hash = self.chain.last().unwrap().hash.clone();
        let index = self.chain.len() as u64;
        let transactions = self.pending_transactions.drain(..).collect();

        let mut new_block = Block::new(index, &previous_hash, transactions);

        println!("\n🤖 PoAI Konsensüs başlatıldı — {} AI node oyluyor...", self.consensus.nodes.len());

        let result = self.consensus.validate_block(&mut new_block);

        if result.approved {
            println!("✅ Blok #{} onaylandı", new_block.header.index);
            println!("   Ortalama AI Skoru: {:.3}", result.average_score);
            println!("   Onay: {}/{}", result.approvals, result.total_nodes);
            println!("   Hash: {}", new_block.hash);
            self.chain.push(new_block);
            self.chain.last()
        } else {
            println!("❌ Blok reddedildi — AI skoru yetersiz ({:.3})", result.average_score);
            None
        }
    }

    pub fn is_valid(&self) -> bool {
        Self::is_valid_chain(&self.chain)
    }

    pub fn get_balance(&self, address: &str) -> f64 {
        let mut balance = 0.0;

        for block in &self.chain {
            for tx in &block.transactions {
                if tx.to == address {
                    balance += tx.amount;
                }
                if tx.from == address {
                    balance -= tx.amount + tx.fee;
                }
            }
        }
        balance
    }

    pub fn block_count(&self) -> usize {
        self.chain.len()
    }

    pub fn print_chain(&self) {
        println!("\n╔══════════════════════════════════════╗");
        println!("║        VERUM Blockchain Durumu        ║");
        println!("╚══════════════════════════════════════╝");
        println!("Toplam Blok: {}", self.chain.len());
        println!("Zincir Geçerli: {}\n", self.is_valid());

        for block in &self.chain {
            println!("─── Blok #{} ───────────────────────────", block.header.index);
            println!("  Hash     : {}", &block.hash[..16]);
            println!("  Önceki   : {}", &block.header.previous_hash[..16]);
            println!("  İşlem    : {}", block.transaction_count());
            println!("  AI Skoru : {:.3}", block.header.ai_consensus_score);
        }
        println!();
    }
}

impl Default for Blockchain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transaction::TransactionType;

    fn funded(amount: f64) -> (Blockchain, Wallet) {
        let mut chain = Blockchain::new();
        let wallet = Wallet::new();
        let tx = Transaction::new(
            FOUNDATION_ADDRESS,
            &wallet.info.address,
            amount,
            TransactionType::Transfer,
        );
        assert!(chain.add_transaction(tx));
        chain.mine_pending_transactions().expect("blok");
        (chain, wallet)
    }

    #[test]
    fn signed_transfer_is_accepted_and_chain_stays_valid() {
        let (mut chain, alice) = funded(100.0);
        assert!(chain.add_transaction(alice.create_transaction("bob", 50.0)));
        assert!(chain.mine_pending_transactions().is_some());
        assert!(chain.is_valid());
    }

    #[test]
    fn pending_spends_cannot_exceed_balance() {
        let (mut chain, alice) = funded(100.0);
        assert!(chain.add_transaction(alice.create_transaction("bob", 80.0)));
        assert!(!chain.add_transaction(alice.create_transaction("carol", 80.0)));
    }

    #[test]
    fn unsigned_forged_and_replayed_transactions_are_rejected() {
        let (mut chain, alice) = funded(100.0);
        let unsigned =
            Transaction::new(&alice.info.address, "bob", 1.0, TransactionType::Transfer);
        assert!(!chain.add_transaction(unsigned));

        let mut forged = Wallet::new().create_transaction("bob", 1.0);
        forged.from = alice.info.address.clone();
        assert!(!chain.add_transaction(forged));

        let mut altered = alice.create_transaction("bob", 1.0);
        altered.to = "mallory".into();
        assert!(!chain.add_transaction(altered));

        let once = alice.create_transaction("bob", 1.0);
        assert!(chain.add_transaction(once.clone()));
        assert!(!chain.add_transaction(once));
    }

    #[test]
    fn peers_cannot_spend_foundation_funds_or_push_tampered_chains() {
        let (chain, _) = funded(100.0);
        let mut other = Blockchain::new();
        let faucet = Transaction::new(FOUNDATION_ADDRESS, "m", 5.0, TransactionType::Transfer);
        assert!(!other.add_network_transaction(faucet));

        let mut tampered = chain.chain.clone();
        tampered[1].transactions[0].amount = 1_000_000.0;
        assert!(!other.replace_chain(tampered));

        // Ağ üzerinden JSON olarak gelen geçerli zincir kabul edilmeli.
        let wire = serde_json::to_string(&chain.chain).expect("json");
        assert!(other.replace_chain(serde_json::from_str(&wire).expect("zincir")));
    }
}
