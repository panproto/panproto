{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE ScopedTypeVariables #-}

-- | Algebraic-law tests for the standard-class instances that make up
-- the binding's typeclass integration.
--
-- Every 'Semigroup' \/ 'Monoid' \/ 'Control.Category.Category' instance
-- the binding exposes claims laws (associativity, identity) in its
-- Haddock; this module discharges those claims against concrete values.
-- For the small enumerated lattices ('Stringency', 'OpticKind') the
-- checks are exhaustive over @['minBound' .. 'maxBound']@, so they are
-- proofs rather than samples. The 'Control.Exception.Exception'
-- hierarchy is checked for the round-trip and parent-catch behaviour a
-- @catch@ at either the specific or the umbrella type depends on.
--
-- These instances are pure (no backend), so this module runs under both
-- the FFI and @native-only@ builds.
module Spec.Laws (tests) where

import Control.Category qualified as Cat
import Control.Exception (Exception, fromException, toException)
import Codec.CBOR.Encoding qualified as Enc
import Codec.CBOR.Read qualified as CBOR
import Codec.CBOR.Write qualified as CBOR
import Data.Aeson (Value (String))
import Data.ByteString qualified as BS
import Data.ByteString.Lazy qualified as LBS
import Data.HashMap.Strict qualified as HM
import Data.Maybe (isJust)
import Data.Text (Text)
import Test.Tasty (TestTree, testGroup)
import Test.Tasty.HUnit (assertBool, testCase, (@?=))

import Panproto.Expr
    ( BuiltinOp (..)
    , Expr (..)
    , Literal (..)
    , Pattern (..)
    , decodeExpr
    , encodeExpr
    )
import Panproto.Gat qualified as Gat
import Panproto.Wire (WireTerm, decodeWireTerm)

import Panproto.Errors
    ( CheckError (..)
    , ExistenceCheckError (..)
    , ExprError (..)
    , GatError (..)
    , GitBridgeError (..)
    , IoError (..)
    , LensError (..)
    , MigrationError (..)
    , PanprotoError (..)
    , ParseError (..)
    , PpStatus (..)
    , ProjectError (..)
    , SchemaValidationError (..)
    , SomePanprotoError
    , VcsError (..)
    )
import Panproto.Lens
    ( LensArr (..)
    , OpticKind (..)
    , ProtolensChain (..)
    , ProtolensStep (..)
    , Stringency (..)
    , identityChain
    )
import Panproto.Migration
    ( HyperResolution (..)
    , Migration (..)
    , buildMigration
    , decodeMigration
    , emptyMigration
    , encodeMigration
    , mapVertex
    , resolve
    )
import Panproto.Hom (ByQuality (..), FoundMorphism (..))
import Panproto.Schema qualified as S

tests :: TestTree
tests =
    testGroup
        "algebraic laws"
        [ migrationCodecLaws
        , exprCodecLaws
        , termCodecLaws
        , chainLaws
        , stringencyLaws
        , opticKindLaws
        , byQualityLaws
        , exceptionLaws
        ]

-- ---------------------------------------------------------------------------
-- Term codec: decodeTermBytes . encodeTermBytes = Right, over every variant

-- | A GAT 'Gat.Term' nesting every variant (Var, App, Case, Hole with
-- and without a name, Let) and a 'Gat.CaseBranch'. The @App@ variant is
-- the only one 'WireRoundtrip' exercises.
bigTerm :: Gat.Term
bigTerm =
    Gat.Let
        "x"
        (Gat.App "f" [Gat.Var "a", Gat.Hole (Just "h"), Gat.Hole Nothing])
        ( Gat.Case
            (Gat.Var "x")
            [Gat.CaseBranch {Gat.constructor = "C", Gat.binders = ["y", "z"], Gat.branchBody = Gat.App "g" [Gat.Var "y"]}]
        )

termCodecLaws :: TestTree
termCodecLaws =
    testGroup
        "Term codec (decode . encode = Right)"
        [ testCase "every Term variant round-trips" $
            Gat.decodeTermBytes (Gat.encodeTermBytes bigTerm) @?= Right bigTerm
        ]

-- ---------------------------------------------------------------------------
-- Expr codec: decodeExpr . encodeExpr = Right, over every variant

-- | One expression nesting every 'Expr' constructor (11), every
-- 'Pattern' constructor (6, via the @case@ arms), and every 'Literal'
-- constructor (9, via 'Lit' and 'PLit'). A round-trip of this single
-- value exercises every hand-written variant codec at once.
bigExpr :: Expr
bigExpr =
    Let "x" (Lit (LInt (-42))) $
        App
            ( Lam "y" $
                Match
                    (Var "y")
                    [ (PWildcard, Lit LNull)
                    , (PVar "v", List [Index (Var "v") (Lit (LInt 0)), Field (Record [("a", Lit (LBool True))]) "a"])
                    , (PLit (LStr "s"), Lit (LFloat 3.5))
                    , (PRecord [("k", PVar "kv")], Lit (LBytes (BS.pack [0, 1, 255])))
                    ,
                        ( PList [PWildcard, PVar "tl"]
                        , Lit
                            ( LList
                                [ LBool False
                                , LNull
                                , LInt 9
                                , LDecimal (wire (Enc.encodeMapLen 0))
                                , LBigInt (wire (Enc.encodeMapLen 0))
                                , LTemporal (wire (Enc.encodeMapLen 0))
                                ]
                            )
                        )
                    , (PConstructor "Just" [PVar "inner"], Builtin OpAdd [Lit (LInt 1), Lit (LRecord [("f", LInt 2)])])
                    ]
            )
            (Lit (LClosure "p" (Var "p") [("cap", LInt 7)]))

wire :: Enc.Encoding -> WireTerm
wire encoding =
    case CBOR.deserialiseFromBytes decodeWireTerm (CBOR.toLazyByteString encoding) of
        Right (rest, term) | LBS.null rest -> term
        Right _ -> error "wire fixture left trailing bytes"
        Left err -> error (show err)

exprCodecLaws :: TestTree
exprCodecLaws =
    testGroup
        "Expr codec (decode . encode = Right)"
        [ testCase "every Expr/Pattern/Literal variant round-trips" $
            decodeExpr (encodeExpr bigExpr) @?= Right bigExpr
        , testCase "every BuiltinOp round-trips through encodeExpr" $
            sequence_
                [ decodeExpr (encodeExpr (Builtin op [])) @?= Right (Builtin op [])
                | op <- [minBound .. maxBound] :: [BuiltinOp]
                ]
        ]

-- ---------------------------------------------------------------------------
-- Migration codec: decodeMigration . encodeMigration = Right, all fields

-- | A migration with /every/ field populated, including the
-- tuple-keyed @label_map@ \/ @resolver@ \/ @expr_resolvers@ and the
-- @(hyper_edge_id, labels)@-keyed @hyper_resolver@ — the complex-key
-- codecs that 'WireRoundtrip' (vertex map + resolver only) leaves
-- untested. @encodeMigration@ is the @mapping@ argument to
-- @pp_mig_compile@, so a mis-encode here silently miscompiles.
fullMigration :: Migration
fullMigration =
    base
        { edgeMap = HM.fromList [(e1, e2)]
        , hyperEdgeMap = HM.fromList [("h1", "h2")]
        , labelMap = HM.fromList [(("h1", "l1"), "l2")]
        , hyperResolver =
            HM.fromList
                [(("h1", ["l1", "l2"]), HyperResolution {targetHyperEdge = "h3", labelRemap = HM.fromList [("l1", "x")]})]
        , exprResolvers = HM.fromList [(("a", "b"), String "expr")]
        , severed = [e2, e1]
        }
  where
    base = buildMigration $ do
        mapVertex "post" "note"
        resolve "post" "text" e1
    e1 = S.Edge {S.src = "post", S.tgt = "text", S.kind = "prop", S.name = Just "text"}
    e2 = S.Edge {S.src = "note", S.tgt = "body", S.kind = "prop", S.name = Just "body"}

migrationCodecLaws :: TestTree
migrationCodecLaws =
    testGroup
        "Migration codec (decode . encode = Right)"
        [ testCase "empty migration round-trips" $
            decodeMigration (encodeMigration emptyMigration) @?= Right emptyMigration
        , testCase "every field round-trips (incl. tuple-keyed + hyper-resolver)" $
            decodeMigration (encodeMigration fullMigration) @?= Right fullMigration
        ]

-- ---------------------------------------------------------------------------
-- ByQuality: Eq/Ord must agree (so it is a safe Set/Map key)

-- | Two morphisms with the same quality score but different maps.
sameScore1, sameScore2, higherScore :: ByQuality
sameScore1 = ByQuality FoundMorphism {vertexMap = HM.fromList [("a", "b")], edgeMap = HM.empty, quality = 0.5}
sameScore2 = ByQuality FoundMorphism {vertexMap = HM.fromList [("c", "d")], edgeMap = HM.empty, quality = 0.5}
higherScore = ByQuality FoundMorphism {vertexMap = HM.empty, edgeMap = HM.empty, quality = 0.9}

byQualityLaws :: TestTree
byQualityLaws =
    testGroup
        "ByQuality (Eq/Ord agreement)"
        [ testCase "equal scores compare EQ and ==, even with different maps" $ do
            compare sameScore1 sameScore2 @?= EQ
            assertBool "== agrees with compare EQ" (sameScore1 == sameScore2)
        , testCase "different scores order by score and are /=" $ do
            compare sameScore1 higherScore @?= LT
            assertBool "/= agrees with compare /= EQ" (sameScore1 /= higherScore)
        ]

-- ---------------------------------------------------------------------------
-- ProtolensChain: Semigroup / Monoid / Category

step :: Text -> ProtolensStep
step n =
    ProtolensStep
        { name = n
        , sourceEndofunctor = "F"
        , targetEndofunctor = "G"
        , lossless = True
        }

ch1, ch2, ch3 :: ProtolensChain
ch1 = ProtolensChain [step "a"]
ch2 = ProtolensChain [step "b", step "c"]
ch3 = ProtolensChain [step "d"]

chainLaws :: TestTree
chainLaws =
    testGroup
        "ProtolensChain"
        [ testCase "(<>) is associative" $
            (ch1 <> ch2) <> ch3 @?= ch1 <> (ch2 <> ch3)
        , testCase "mempty is a left identity" $
            mempty <> ch1 @?= ch1
        , testCase "mempty is a right identity" $
            ch1 <> mempty @?= ch1
        , testCase "mempty is identityChain" $
            (mempty :: ProtolensChain) @?= identityChain
        , testCase "LensArr (.) is associative" $
            ((lc Cat.. lb) Cat.. la) @?= (lc Cat.. (lb Cat.. la))
        , testCase "LensArr id is a two-sided identity" $ do
            (Cat.id Cat.. la) @?= la
            (la Cat.. Cat.id) @?= la
        ]
  where
    la = LensArr ch1 :: LensArr () ()
    lb = LensArr ch2 :: LensArr () ()
    lc = LensArr ch3 :: LensArr () ()

-- ---------------------------------------------------------------------------
-- Stringency / OpticKind: exhaustive lattice-monoid laws

stringencyLaws :: TestTree
stringencyLaws = enumMonoidLaws "Stringency" ([minBound .. maxBound] :: [Stringency])

opticKindLaws :: TestTree
opticKindLaws = enumMonoidLaws "OpticKind" ([minBound .. maxBound] :: [OpticKind])

-- | Exhaustively verify the monoid laws for a finite, enumerable
-- carrier: associativity over every triple and both identities over
-- every element. A failure pinpoints which combination broke.
enumMonoidLaws :: (Monoid a, Eq a, Show a) => String -> [a] -> TestTree
enumMonoidLaws name universe =
    testGroup
        name
        [ testCase "(<>) is associative (all triples)" $
            sequence_
                [ (x <> y) <> z @?= x <> (y <> z)
                | x <- universe
                , y <- universe
                , z <- universe
                ]
        , testCase "mempty is a left identity (all elements)" $
            sequence_ [mempty <> x @?= x | x <- universe]
        , testCase "mempty is a right identity (all elements)" $
            sequence_ [x <> mempty @?= x | x <- universe]
        ]

-- ---------------------------------------------------------------------------
-- Exception hierarchy

-- | Each domain child must (1) round-trip through 'SomeException' so a
-- @catch \@ChildError@ at the throw type recovers it, and (2) be
-- recoverable as the umbrella 'SomePanprotoError' so a catch-all
-- handler intercepts it.
childLaws :: (Eq e, Exception e) => String -> e -> TestTree
childLaws name e =
    testCase name $ do
        assertBool "round-trips through SomeException" $
            fromException (toException e) == Just e
        assertBool "catchable as SomePanprotoError" $
            isJust (fromException (toException e) :: Maybe SomePanprotoError)

exceptionLaws :: TestTree
exceptionLaws =
    testGroup
        "Exception hierarchy"
        [ childLaws "PanprotoError" (PanprotoError StatusOperation Nothing)
        , childLaws "SchemaValidationError" (SchemaValidationError StatusOperation Nothing)
        , childLaws "CheckError" (CheckError StatusOperation Nothing)
        , childLaws "ExistenceCheckError" (ExistenceCheckError StatusOperation Nothing)
        , childLaws "ExprError" (ExprError StatusOperation Nothing)
        , childLaws "GatError" (GatError StatusOperation Nothing)
        , childLaws "GitBridgeError" (GitBridgeError StatusOperation Nothing)
        , childLaws "IoError" (IoError StatusOperation Nothing)
        , childLaws "LensError" (LensError StatusOperation Nothing)
        , childLaws "MigrationError" (MigrationError StatusOperation Nothing)
        , childLaws "ParseError" (ParseError StatusOperation Nothing)
        , childLaws "ProjectError" (ProjectError StatusOperation Nothing)
        , childLaws "VcsError" (VcsError StatusOperation Nothing)
        , testCase "distinct children do not alias each other" $ do
            (fromException (toException (ParseError StatusOperation Nothing)) :: Maybe MigrationError)
                @?= Nothing
            (fromException (toException (MigrationError StatusOperation Nothing)) :: Maybe ParseError)
                @?= Nothing
        ]
