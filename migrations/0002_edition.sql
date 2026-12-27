-- Bản cài luật của ván lúc tạo. Ván cũ là bản 1, phát lại phải ra đúng kết quả cũ.
ALTER TABLE matches ADD COLUMN edition INTEGER NOT NULL DEFAULT 1;
