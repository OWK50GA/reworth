# **Reworth — Mobile Application Scope**

**Development duration:** 7 days  
**Platform:** Mobile application  
**Scope:** UI/UX design and frontend implementation

## **1\. Product Overview**

Reworth is a marketplace that allows consumers to buy, sell and transfer unused prepaid services, subscriptions, tickets, memberships and access privileges.

For example, someone who purchases a package of ten gym sessions but only uses three can sell the remaining seven sessions to another person at a discounted price.

Unlike conventional marketplaces, the products traded on Reworth are time-sensitive. Subscriptions expire, event dates approach, and unused service credits eventually become worthless.

Consequently, the application should prioritize speed, discovery, real-time information and convenience.

The experience should combine the simplicity of a consumer marketplace with the responsiveness of a trading platform.

## **2\. Design Direction**

The application should feel:

- Modern, trustworthy and financially credible.
- Fast, responsive and intuitive.
- Consumer-friendly rather than overly technical.
- Visually clean without sacrificing useful information.
- Dynamic, particularly when displaying prices, discounts and expiry information.

Although Reworth uses blockchain technology internally, it should not look or feel like a cryptocurrency application.

Users should interact with familiar currencies, balances, purchases and digital passes.

The visual identity, colour palette, typography and component styling are open for exploration.

## **3\. Application Navigation**

The suggested primary navigation consists of five tabs:

1. **Home** — Personalized marketplace discovery.
2. **Explore** — Search and browse available products.
3. **My Assets** — Owned subscriptions, passes and service credits.
4. **Activity** — Purchases, sales, transfers and redemptions.
5. **Profile** — Account, balance and preferences.

Notifications should be easily accessible from the main application screens.

The navigation structure can be adjusted if a better user experience is identified during design.

## **4\. Screens and Functional Requirements**

### **4.1 Onboarding and Authentication**

Introduce users to the product and allow them to create or access their accounts.

Required screens:

- Splash screen.
- Onboarding screens.
- Sign up.
- Sign in.
- Basic profile setup.

Onboarding should communicate three principal benefits: recover unused value, discover discounted services and transfer prepaid purchases securely.

Keep onboarding short.

### **4.2 Home**

The home screen is the primary discovery surface.

Suggested sections:

- Search bar.
- Product categories.
- Personalized recommendations.
- Recently listed offers.
- Expiring soon.
- Significant discounts.
- Offers from followed merchants.
- Popular services.

Product cards should display:

- Product name and image.
- Merchant name.
- Original remaining value.
- Current asking price.
- Percentage discount.
- Remaining quantity, where applicable.
- Expiry date or countdown.
- Product category.

Time-sensitive opportunities should be visually distinguishable without making the entire interface feel urgent.

### **4.3 Explore and Search**

Allow users to discover specific products, merchants and purchasing opportunities.

Required functionality:

- Search by product or merchant.
- Category browsing.
- Filtering by price, discount, location and remaining validity.
- Sorting by newest listings, lowest price, highest discount and nearest expiry.
- Search results.
- Empty search states.

Users should also be able to save their search preferences and receive notifications when matching products become available.

### **4.4 Listing Details**

Display all information required to make a purchasing decision.

The screen should contain:

- Product images and description.
- Merchant information.
- Current asking price.
- Original remaining value.
- Buyer savings.
- Remaining quantity or subscription duration.
- Expiry date and countdown.
- Redemption instructions.
- Location, where applicable.
- Transfer restrictions.
- Verification status.
- Purchase button.

The purchase action should remain easily accessible.

Users should clearly understand exactly what they are buying, particularly when purchasing partially consumed subscriptions or service packages.

### **4.5 Merchant Profile**

A public-facing profile for businesses whose products are available on Reworth.

Display:

- Merchant name, logo and description.
- Business category.
- Location and contact information, where applicable.
- Available listings.
- Redemption information.
- Follow or unfollow button.

Following a merchant allows users to discover new listings associated with that business.

### **4.6 Purchase Flow**

The purchasing experience should be short and straightforward.

Required stages:

1. Review purchase.
2. Confirm quantity, where applicable.
3. Review price, fees and total payment.
4. Confirm payment.
5. Display settlement progress.
6. Display purchase confirmation.

The settlement screen should accommodate processing, successful, failed and expired transactions.

Users should be able to access their newly purchased entitlement immediately after successful settlement.

### **4.7 My Assets**

This section represents the user's collection of prepaid services and access rights.

Assets may include:

- Event tickets.
- Subscriptions.
- Memberships.
- Service credits.
- Access passes.

Each asset should display its current status, remaining value, quantity and expiry.

Suggested filters:

- Active.
- Listed for sale.
- Pending transfer.
- Redeemed.
- Expired.

The interface should feel like a digital wallet for services rather than a cryptocurrency wallet.

### **4.8 Owned Asset Details**

Display detailed information about an entitlement owned by the user.

Required information:

- Product and merchant details.
- Remaining quantity or validity.
- Original purchase value.
- Expiry information.
- Usage and redemption history.
- Current listing status.
- Applicable restrictions.

Available actions:

- Redeem.
- Sell.
- Transfer.
- Manage existing listing.

Actions should be displayed according to the asset's eligibility and current state.

### **4.9 Redemption**

Allow users to utilize the services they own.

Depending on the product, redemption may involve presenting a QR code or requesting the consumption of a specified quantity.

Required screens or components:

- Redemption instructions.
- Redemption QR code.
- Quantity selection, where applicable.
- Redemption confirmation.
- Updated remaining balance.

The interface should prevent users from attempting to redeem expired, transferred or temporarily locked assets.

### **4.10 Create Listing**

Allow users to list eligible assets for resale.

The listing flow should include:

- Asset selection.
- Available quantity.
- Quantity to sell, if divisible.
- Original remaining value.
- Asking price.
- Applicable fees.
- Estimated seller proceeds.
- Listing expiry.
- Review and confirmation.

The user should understand how much they will receive before publishing a listing.

For the initial version, listings will use fixed asking prices.

### **4.11 Manage Listings**

Allow sellers to monitor and manage their active listings.

Required functionality:

- View active listings.
- View current asking prices.
- Update asking price.
- Cancel listing.
- View remaining time.
- View pending and completed sales.

The experience should make price adjustments quick, especially for products approaching expiry.

### **4.12 Direct Transfer**

Allow users to transfer eligible assets to another Reworth user without necessarily listing them for sale.

Required components:

- Recipient identification.
- Quantity selection, where applicable.
- Transfer summary.
- Confirmation.
- Transfer status.

This is a secondary feature and can be implemented after the main purchasing and selling flows.

### **4.13 Watchlist and Buy Interests**

Users should not need to constantly monitor the marketplace to find desirable offers.

Allow users to express interest in specific products, merchants or categories.

A buy interest may contain:

- Desired product or category.
- Preferred merchant.
- Maximum acceptable price.
- Minimum remaining quantity.
- Minimum remaining validity.
- Notification preferences.

When a matching listing becomes available, the user should receive a push notification.

Buy interests do not automatically execute purchases or commit user funds in the initial version.

### **4.14 Notifications**

Provide an in-app notification centre alongside mobile push notifications.

Notification types include:

- New matching listings.
- Price reductions.
- Offers from followed merchants.
- Successful purchases.
- Successful sales.
- Incoming transfers.
- Upcoming asset expiry.
- Failed or pending transactions.

Where appropriate, tapping a notification should navigate directly to the relevant listing, asset or transaction.

Speed of access from notification to purchase is an important part of the product experience.

### **4.15 Balance and Payments**

Provide a familiar financial interface for managing available purchasing funds.

Required components:

- Available balance.
- Pending balance, where applicable.
- Add funds.
- Withdraw funds.
- Payment history.

Balances should be presented in familiar fiat currency.

For the hackathon demonstration, funding and withdrawals may be simulated. The interface should clearly distinguish demonstration funds from real money.

### **4.16 Activity and Transaction History**

Provide a unified record of user activity.

Activity types:

- Purchases.
- Sales.
- Transfers.
- Redemptions.
- Deposits and withdrawals.
- Cancelled or failed transactions.

Each transaction should have a detail view showing its amount, date, associated product and current status.

### **4.17 Profile and Settings**

Required functionality:

- Personal information.
- Account settings.
- Notification preferences.
- Followed merchants.
- Currency preferences.
- Help and support.
- Sign out.

## **5\. Supported Product Types**

The interface should accommodate three generic product types rather than designing a completely different experience for every industry.

| Product type | Example           | Important information                   |
| ------------ | ----------------- | --------------------------------------- |
| Single-use   | Event ticket      | Event date, location, redemption status |
| Unit-based   | Coworking credits | Remaining units, price per unit, expiry |
| Time-based   | Subscription      | Remaining duration, expiration date     |

These products should share reusable UI components while displaying information relevant to their individual consumption models.

## **6\. Real-Time Experience**

The marketplace should be designed with frequently changing information in mind.

Important interactions include:

- New listings appearing without manual refresh.
- Asking prices updating dynamically.
- Listings becoming unavailable after purchase.
- Expiry countdowns.
- Live transaction status updates.
- Push notifications for relevant opportunities.

If a listing becomes unavailable while a user is viewing it, the interface should communicate this clearly and disable the purchase action.

Avoid misleading countdowns, artificial scarcity and unnecessary urgency.

## **7\. Reusable UI Components**

The design system should include:

- Product and listing cards.
- Owned asset cards.
- Merchant cards.
- Price and discount displays.
- Expiry countdowns.
- Quantity selectors.
- Transaction status indicators.
- Search and filter components.
- Notification cards.
- Balance displays.
- Confirmation dialogs and bottom sheets.
- QR code presentation.
- Loading skeletons.
- Empty and error states.

Components should support consistent styling and behaviour throughout the application.

## **8\. Development Priorities**

### **P0 — Essential**

- Authentication.
- Home and marketplace.
- Search and discovery.
- Listing details.
- Purchase and settlement flow.
- My Assets.
- Owned asset details.
- Create and manage listings.
- Redemption.
- Watchlist and buy interests.
- Push notifications.
- Basic balance and transaction history.

### **P1 — Secondary**

- Dedicated merchant profiles.
- Direct asset transfers.
- Advanced filtering.
- Detailed notification preferences.
- Additional personalization.
- Advanced profile settings.

### **P2 — Future Features**

- Automatic price reductions.
- Binding buy orders and automatic purchasing.
- Auctions and bidding.
- Negotiation between buyers and sellers.
- Advanced recommendations.
- Market pricing and historical price analytics.

P2 features are not required for the hackathon.

## **9\. Design and Development Workflow**

Frontend work should begin immediately using mock data.

The backend API contracts will be provided separately. Until then, the frontend should use reusable data models and a replaceable mock data layer.

Avoid tightly coupling components to temporary mock responses.

The first design milestone should establish:

- Visual identity and design system.
- Application navigation.
- Home and marketplace screens.
- Listing details.
- Owned asset screens.
- Purchase and listing creation flows.

The remaining screens can be developed around these core experiences.

## **10\. Expected Deliverables**

By the end of the development period:

- A consistent mobile application design system.
- Functional mobile application screens.
- Integration with the provided backend APIs.
- Working push notifications.
- Real-time marketplace and transaction updates.
- Appropriate loading, error and empty states.
- An installable application build suitable for demonstration.

The primary objective is to deliver a complete, polished consumer journey from discovering an opportunity to purchasing, owning, reselling and redeeming a prepaid service.
