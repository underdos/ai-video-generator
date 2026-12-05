-- The thumbnail the Operator chose among the Publish Kit's options (an asset
-- key such as 'thumbnail-2.png'). NULL means the first option.
ALTER TABLE publish_kits ADD COLUMN thumbnail TEXT;
